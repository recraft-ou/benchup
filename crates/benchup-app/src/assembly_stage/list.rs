//! One row per saved fitting. Edit a copy in the three-step dialog.
use super::*;
use catalog::Family;

enum Command {
    Pick(u64),
    Edit(u64),
    Remove(u64),
}

fn summary(ui: &mut egui::Ui, f: &Fitting, sub: &str, check: bool) {
    let c = Palette::for_ui(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.), Sense::hover());
    let p = ui.painter_at(rect);
    symbol(
        &p,
        rect.left_center() + vec2(22., 0.),
        40.,
        Family::of(f).symbol(f.alternate),
        c.muted,
    );
    let x = rect.left() + 49.;
    let text = p.with_clip_rect(Rect::from_min_max(
        pos2(x, rect.top()),
        rect.max - vec2(if check { 24. } else { 0. }, 0.),
    ));
    txt(
        &text,
        pos2(x, rect.center().y - 9.),
        Align2::LEFT_CENTER,
        product(f).0,
        13.,
        c.ink,
    );
    txt(
        &text,
        pos2(x, rect.center().y + 9.),
        Align2::LEFT_CENTER,
        sub,
        11.5,
        c.muted,
    );
    if check {
        badge(&p, rect.right_center() - vec2(11., 0.), false);
    }
}
fn orientation(f: &Fitting) -> &'static str {
    if f.vertical {
        tr!("drawings.vertical")
    } else {
        tr!("drawings.horizontal")
    }
}
fn detail(m: &Model, f: &Fitting) -> String {
    let spec = match f.kind {
        Hinge if f.lid => format!("{} · {}°", lid::edge_name(f.front), f.limit),
        Hinge => format!("{} × {}°", f.count, f.limit),
        Slide => format!("{} mm", f.limit),
        Pull if !f.knob => orientation(f).into(),
        _ => product(f).1,
    };
    format!("{} · {}", name(m, f.part), spec)
}
fn handle_center(f: &Fitting, b: Bounds) -> [f64; 2] {
    let d = b.hi - b.lo;
    let [x, y] = f.handle_displacement(b);
    [d.x * 500. + x, d.z * 500. - y]
}
pub(super) fn vertical_edge(f: &Fitting) -> &'static str {
    if f.horizontal_mount() {
        tr!("core.camera.back")
    } else {
        tr!("core.camera.top")
    }
}
fn row_button(ui: &mut egui::Ui, icon: &'static str, text: &str) -> bool {
    let c = Palette::for_ui(ui);
    let r = ui
        .add_sized(
            [ui.available_width(), 28.],
            icons::labeled_button(icon, RichText::new(text).size(12.), c.muted)
                .frame(true)
                .frame_when_inactive(false)
                .corner_radius(6)
                .wrap(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if r.hovered() || r.has_focus() {
        ui.painter()
            .rect_stroke(r.rect, 6, Stroke::new(1., c.muted), StrokeKind::Inside);
    }
    r.clicked()
}
impl BenchUpApp {
    pub(super) fn assembly_list(&mut self, ui: &mut egui::Ui) {
        let m = &self.doc.model;
        let a = &mut self.assembly;
        let curr = &self.general_settings.stock.currency;
        let c = Palette::for_ui(ui);
        let working = a.pending(m);
        let mut cmd = None;
        if !working
            && !m.objects.is_empty()
            && action(ui, &format!("+  {}", tr!("assembly.add_assembly")), true)
        {
            a.dialog = Some(Dialog::Add);
        }
        ui.add_space(8.);
        workshop_controls::group_heading(
            ui,
            tr!("assembly.in_project"),
            Some(&m.fittings.len().to_string()),
        );
        if m.fittings.is_empty() {
            ui.text_weak(tr!("assembly.none_saved"));
        }
        let query = if m.fittings.len() > 5 && !working {
            self.outliner_filter.trim().to_lowercase()
        } else {
            String::new()
        };
        for (&id, f) in &m.fittings {
            let sub = detail(m, f);
            if !query.is_empty()
                && !format!("{} {sub}", f.product())
                    .to_lowercase()
                    .contains(&query)
            {
                continue;
            }
            let selected = a.active == Some(id);
            ui.push_id(("assembly_row", id), |ui| {
                egui::Frame::new()
                    .corner_radius(9)
                    .inner_margin(6)
                    .fill(if selected {
                        c.hovered
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(Stroke::new(1., c.border))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let info = ui.scope(|ui| summary(ui, f, &sub, true));
                        if ui
                            .interact(
                                info.response.rect,
                                ui.scope_id().with("view"),
                                Sense::click(),
                            )
                            .on_hover_text(format!("{} · {sub}", product(f).0))
                            .clicked()
                            && !working
                        {
                            cmd = Some(Command::Pick(id));
                        }
                        if working && selected {
                            ui.separator();
                            if row_button(ui, "rename", tr!("router.edit")) {
                                cmd = Some(Command::Edit(id));
                            }
                        } else if !working {
                            ui.separator();
                            ui.columns(2, |cols| {
                                if row_button(&mut cols[0], "rename", tr!("router.edit")) {
                                    cmd = Some(Command::Edit(id));
                                }
                                if row_button(&mut cols[1], "delete", tr!("common.remove")) {
                                    cmd = Some(Command::Remove(id));
                                }
                            });
                        }
                    });
            });
        }
        if !m.fittings.is_empty() {
            ui.separator();
            lid::stat(
                ui,
                tr!("assembly.saved_only"),
                cost(curr, m.hardware_cost(&BTreeSet::new())),
            );
            lid::stat(
                ui,
                tr!("assembly.linked"),
                m.fittings.values().map(|f| f.holes.len()).sum::<usize>(),
            );
        }
        let sheet = a.show_pattern();
        match cmd {
            Some(Command::Pick(id)) => {
                self.select_fitting(id);
                if sheet {
                    self.assembly_drilling(true);
                }
            }
            Some(Command::Edit(id)) => {
                // Leave the current selection, view and any inline adjustments
                // untouched on Cancel, even if another row was edited.
                let fitting = if working && a.active == Some(id) {
                    &a.draft
                } else {
                    &m.fittings[&id]
                };
                a.dialog = Some(Dialog::Edit(wizard::Wizard::edit(m, fitting, id)));
            }
            Some(Command::Remove(id)) => a.dialog = Some(Dialog::Remove(id)),
            None => return,
        }
        ui.ctx().request_repaint();
    }
    pub(super) fn remove_dialog(&mut self, ctx: &egui::Context, id: u64) {
        let Some(f) = self.doc.model.fittings.get(&id).cloned() else {
            return;
        };
        let (mut cancel, mut remove) = (false, false);
        let response = Modal::new("assembly_remove", 430.).show(ctx, |modal| {
            modal.header(|ui| {
                ui.text_heading(tr!("assembly.remove_title"));
            });
            modal.body(|ui| {
                summary(ui, &f, &detail(&self.doc.model, &f), false);
                ui.text_weak(tr!("assembly.keep_parts"));
                lid::heading_row(ui, tr!("assembly.to_remove"));
                lid::stat(
                    ui,
                    tr!("assembly.hardware"),
                    format!("{} × {}", f.quantity(), product(&f).0),
                );
                if f.max_travel() > 0. {
                    lid::stat(
                        ui,
                        tr!("assembly.motion"),
                        format!("{}{}", f.limit, unit(&f)),
                    );
                }
                lid::stat(ui, tr!("assembly.linked"), f.holes.len());
                lid::stat(
                    ui,
                    tr!("assembly.cost"),
                    cost(&self.general_settings.stock.currency, f.cost()),
                );
            });
            modal.footer(|ui| {
                cancel = ui.button(tr!("common.cancel")).clicked();
                let c = Palette::for_ui(ui);
                remove = ui
                    .add(
                        egui::Button::new(
                            RichText::new(tr!("assembly.remove_project")).color(c.surface),
                        )
                        .fill(c.accent),
                    )
                    .clicked();
            });
        });
        if remove {
            self.commit_fitting(ctx, Some(id), &f, true);
        } else if !cancel && !response.should_close() {
            self.assembly.dialog = Some(Dialog::Remove(id));
        }
    }
    pub(super) fn add_dialog(&mut self, ctx: &egui::Context) {
        let a = &mut self.assembly;
        let m = &self.doc.model;
        let part = self
            .selected
            .iter()
            .copied()
            .find(|id| m.objects.contains_key(id))
            .unwrap_or(a.draft.part);
        let mut pick = None;
        let mut cancel = false;
        let response = Modal::new("assembly_add", 440.).show(ctx, |modal| {
            modal.header(|ui| {
                ui.text_heading(tr!("assembly.add_assembly"));
            });
            modal.body(|ui| {
                ui.text_weak(tr!("assembly.choose_hardware"));
                ui.add_space(6.);
                for family in [
                    Family::Handles,
                    Family::Knobs,
                    Family::Lid,
                    Family::Door,
                    Family::Slides,
                    Family::Pins,
                ] {
                    let mut entries = a
                        .options
                        .catalog
                        .items
                        .iter()
                        .filter(|it| it.family == family);
                    let Some(item) = entries
                        .clone()
                        .find(|it| Some(it.id) == a.options.catalog.preferred_id(family))
                        .or_else(|| entries.next())
                    else {
                        continue;
                    };
                    let exists = family == Family::Lid
                        && m.fittings.values().any(|f| f.lid && f.part == part);
                    let sub = if exists {
                        tr!("assembly.in_project").to_owned()
                    } else {
                        item.detail()
                    };
                    let title = if matches!(family, Family::Handles | Family::Knobs) {
                        item.name()
                    } else {
                        family.task()
                    };
                    if ui
                        .add_enabled_ui(!exists, |ui| {
                            catalog::artwork(
                                ui,
                                family,
                                item.alt,
                                title,
                                &sub,
                                &cost(&self.general_settings.stock.currency, item.price),
                                false,
                            )
                        })
                        .inner
                    {
                        pick = Some(item.clone());
                    }
                }
            });
            modal.footer(|ui| {
                cancel = ui.button(tr!("common.cancel")).clicked();
            });
        });
        if let Some(item) = pick {
            self.start_assembly(&item);
        } else if !cancel && !response.should_close() {
            a.dialog = Some(Dialog::Add);
        }
    }
}
pub(super) fn inspector(ui: &mut egui::Ui, a: &mut State) {
    let f = &a.draft;
    summary(ui, f, &product(f).1, false);
    if !a.show_pattern()
        && f.max_travel() > 0.
        && a.options.mode == Mode::Hardware
        && action(ui, tr!("assembly.test"), false)
    {
        a.options.mode = Mode::Motion;
        a.position = a.end();
    }
}
pub(super) fn handle_summary(ui: &mut egui::Ui, m: &Model, f: &Fitting) {
    if !f.knob {
        lid::stat(ui, tr!("joinery.orientation"), orientation(f));
    }
    if let Some(b) = f.bounds(m, f.part) {
        let [x, y] = handle_center(f, b);
        lid::stat(ui, tr!("core.camera.left"), format!("{x:.1} mm"));
        lid::stat(ui, vertical_edge(f), format!("{y:.1} mm"));
    }
    handle::diagram_readonly(ui, m, f);
}
pub(super) fn sheet_controls(ui: &mut egui::Ui, m: &Model, f: &Fitting, index: &mut usize) {
    let Ok(layout) = f.layout(m) else { return };
    let faces = viewport::pattern_faces(&layout);
    if faces.len() > 1 {
        lid::heading_row(ui, tr!("assembly.board_to_drill"));
        ui.horizontal_wrapped(|ui| {
            for (i, (id, _, _)) in faces.iter().enumerate() {
                ui.selectable_value(index, i, name(m, *id));
            }
        });
    }
    if f.kind != Pull || !f.drill {
        return;
    }
    let Some(b) = f.bounds(m, f.part) else {
        return;
    };
    let mut points: Vec<_> = layout
        .bores
        .iter()
        .map(|hole| {
            let x = hole.center.x - b.lo.x;
            let y = if f.front == Fitting::BOTTOM {
                hole.center.z - b.lo.z
            } else {
                b.hi.z - hole.center.z
            };
            [x * 1000., y * 1000.]
        })
        .collect();
    points.sort_by(|a, b| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
    lid::stat(ui, tr!("assembly.linked"), points.len());
    lid::stat(ui, tr!("joinery.diameter"), "5 mm");
    lid::stat(ui, tr!("router.depth"), tr!("drill.through"));
    lid::heading_row(ui, tr!("assembly.hole_centers"));
    let mut table = InspectorTable::new(
        ui.available_width(),
        [Column::fixed(32.), Column::flex(1.), Column::flex(1.)],
    )
    .striped();
    table.header(ui, ["#", tr!("core.camera.left"), vertical_edge(f)]);
    for (i, pt) in points.iter().enumerate() {
        table.row(ui, i, |col, cell| {
            cell.text_label(if col == 0 {
                (i + 1).to_string()
            } else {
                format!("{:.1} mm", pt[col - 1])
            });
        });
    }
}
