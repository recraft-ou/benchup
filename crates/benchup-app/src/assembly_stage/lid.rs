//! Guided box hinge setup. The draft stays outside the document until Review.
use super::*;

pub(in crate::app::assembly_stage) fn edge_name(frame: u8) -> &'static str {
    match frame {
        0 => tr!("core.camera.back"),
        1 => tr!("core.camera.left"),
        2 => tr!("core.camera.front"),
        _ => tr!("core.camera.right"),
    }
}
pub(super) fn heading(step: u8) -> &'static str {
    match step {
        0 => tr!("assembly.lid_open"),
        1 => tr!("assembly.hinges"),
        2 => tr!("assembly.drilling"),
        _ => tr!("assembly.lid_review"),
    }
}
fn finish(f: &Fitting) -> &str {
    if let Some(spec) = &f.spec {
        return &spec.finish;
    }
    f.product()
        .split_once(" · ")
        .map_or(f.product(), |(_, v)| v)
}
impl State {
    pub(in crate::app::assembly_stage) fn horizontal(m: &Model, id: u64) -> bool {
        m.is_board_object(id)
            && !m.is_hidden(id)
            && !m.is_locked(id)
            && Fitting::default().bounds(m, id).is_some_and(|b| {
                let d = b.hi - b.lo;
                d.z > 0.008 && d.z < d.x.min(d.y) * 0.5 && d.x.max(d.y) >= 0.084
            })
    }
    pub(in crate::app::assembly_stage) fn suggest_lid(m: &Model, options: &Options) -> Option<u64> {
        // Only preselect a top spanning a box. Shelves and loose panels remain
        // available through explicit selection.
        let candidate = m
            .objects
            .keys()
            .copied()
            .filter(|&id| Self::horizontal(m, id))
            .filter_map(|id| Some((id, Fitting::default().bounds(m, id)?.hi.z)))
            .max_by(|a, b| a.1.total_cmp(&b.1))?
            .0;
        let mut f = Self::lid_draft(options, candidate);
        ((0..4)
            .filter(|&i| {
                f.lid_edge(m, i);
                f.support.is_some()
            })
            .take(3)
            .count()
            == 3)
            .then_some(candidate)
    }
    pub(super) fn lid_draft(o: &Options, id: u64) -> Fitting {
        let mut f = Fitting {
            part: id,
            lid: true,
            front: o.lid_edge.min(3),
            limit: o.lid_limit.clamp(1., 110.),
            count: o.lid_count.clamp(2, 4),
            alternate: o.lid_steel,
            unit_price: if o.lid_steel { 4.5 } else { 6.5 },
            offset: o.lid_gap,
            drill: o.lid_drill,
            ..Default::default()
        };
        if let Some(item) = o.catalog.preferred(&f) {
            item.apply(&mut f);
        }
        f
    }
    #[cfg(test)]
    pub(in crate::app::assembly_stage) fn begin_lid(
        &mut self,
        m: &Model,
        id: u64,
        explicit: bool,
    ) -> bool {
        if !Self::horizontal(m, id) {
            return false;
        }
        let mut f = Self::lid_draft(&self.options, id);
        for i in 0..4 {
            f.lid_edge(m, (self.options.lid_edge.min(3) + i) % 4);
            if f.support.is_some() {
                break;
            }
        }
        if f.support.is_none() {
            if !explicit {
                return false;
            }
            f.lid_edge(m, self.options.lid_edge.min(3));
        }
        self.active = None;
        self.draft = f;
        self.reset();
        let step = if explicit {
            0
        } else {
            self.options.lid_step.min(3)
        };
        let model = self.options.lid_model;
        self.go_lid(step);
        if !explicit {
            self.options.lid_model = model;
        }
        self.position = self.draft.limit.min(if step == 1 {
            90.
        } else if step == 3 {
            0.
        } else {
            65.
        });
        true
    }
    pub(in crate::app::assembly_stage) fn go_lid(&mut self, step: u8) {
        self.editing = true;
        self.options.lid_step = step;
        self.options.mode = match step {
            1 => Mode::Hardware,
            2 => Mode::Mounting,
            _ => Mode::Motion,
        };
        self.options.lid_model = false;
        self.lid_saved = false;
        self.error = None;
        self.playing = false;
        self.closing = false;
        self.position = match step {
            0 => self.end().min(65.),
            1 => self.end(),
            3 => 0.,
            _ => self.position,
        };
    }
    pub(super) fn bill(&self, m: &Model) -> Vec<(String, usize, f64)> {
        lines(m, &BTreeSet::new())
    }
}
pub(super) fn guide(ui: &mut egui::Ui, a: &mut State) {
    let c = Palette::for_ui(ui);
    for i in 0..4 {
        let active = !a.lid_saved && a.options.lid_step == i;
        let done = a.lid_saved || i < a.options.lid_step;
        let (r, res) = hit(ui, vec2(ui.available_width(), 48.), heading(i));
        let p = ui.painter_at(r);
        if active || res.hovered() {
            p.rect_filled(
                r,
                8,
                if active {
                    c.accent.gamma_multiply(0.12)
                } else {
                    c.hovered
                },
            );
        }
        let at = r.left_center() + vec2(19., 0.);
        let status = if active {
            c.accent
        } else if done {
            Color32::from_rgb(75, 155, 105)
        } else {
            c.border
        };
        p.circle(
            at,
            11.,
            if active { status } else { Color32::TRANSPARENT },
            Stroke::new(1., status),
        );
        if done {
            p.line_segment(
                [at + vec2(-4., 0.), at + vec2(-1., 3.)],
                Stroke::new(1.6, status),
            );
            p.line_segment(
                [at + vec2(-1., 3.), at + vec2(5., -4.)],
                Stroke::new(1.6, status),
            );
        } else {
            txt(
                &p,
                at,
                Align2::CENTER_CENTER,
                i + 1,
                12.,
                if active { c.surface } else { c.muted },
            );
        }
        let f = &a.draft;
        let detail = match i {
            0 => format!("{} · {}°", edge_name(f.front), f.limit),
            1 => format!("{} × {}", f.count, finish(f)),
            2 => tr!("assembly.holes", if f.drill { 4 * f.count } else { 0 }),
            _ if a.contact().is_some() => tr!("assembly.contact").into(),
            _ if a.lid_saved => tr!("start.saved").into(),
            _ => tr!("assembly.lid_try_open").into(),
        };
        txt(
            &p,
            at + vec2(22., -9.),
            Align2::LEFT_CENTER,
            heading(i),
            13.,
            if active { c.accent } else { c.ink },
        );
        txt(
            &p,
            at + vec2(22., 9.),
            Align2::LEFT_CENTER,
            detail,
            11.5,
            c.muted,
        );
        if active {
            symbol(
                &p,
                r.right_center() - vec2(13., 0.),
                15.,
                Symbol::Arrow,
                c.accent,
            )
        }
        if res.clicked() {
            a.go_lid(i)
        }
    }
}
pub(super) fn heading_row(ui: &mut egui::Ui, name: &str) {
    ui.add_space(5.);
    ui.separator();
    ui.add_space(5.);
    ui.label(
        RichText::new(name.to_uppercase())
            .size(11.)
            .strong()
            .color(Palette::for_ui(ui).muted),
    );
    ui.add_space(4.);
}
pub(super) fn stat(ui: &mut egui::Ui, label: &str, value: impl ToString) {
    let mut table =
        InspectorTable::new(ui.available_width(), [Column::flex(1.3), Column::flex(1.)]);
    table.row(ui, ui.next_auto_id(), |i, ui| {
        if i == 0 {
            ui.text_weak(label);
        } else {
            ui.text_label(value.to_string());
        }
    });
}
fn opening(ui: &mut egui::Ui, m: &Model, a: &mut State) {
    panels::support(ui, m, a);
    heading_row(ui, tr!("assembly.lid_up"));
    let before = a.draft.limit;
    panels::angles(ui, &mut a.draft.limit);
    if before != a.draft.limit {
        a.options.lid_limit = a.draft.limit;
        a.playing = false;
        a.position = a.position.min(a.draft.limit);
    }
    playback(ui, a);
}
fn placement(ui: &mut egui::Ui, m: &Model, a: &mut State, curr: &str) {
    let f = &mut a.draft;
    let Some(body) = f.bounds(m, f.part) else {
        return;
    };
    heading_row(ui, tr!("app.model"));
    let (t, spec) = product(f);
    if catalog::artwork(
        ui,
        catalog::Family::Lid,
        f.alternate,
        t,
        &spec,
        &cost(curr, f.unit_price),
        false,
    ) {
        a.dialog = Some(Dialog::Edit(wizard::Wizard::new(m, f.clone(), a.active)));
    }
    heading_row(ui, tr!("assembly.placement"));
    let span = (body.hi.x - body.lo.x) * 1000.;
    let max = f.max_lid_count(body);
    inspector_field(ui, "lid_qty", tr!("estimate_pdf.quantity"), |ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 48.).max(30.);
        ui.control_slider(egui::Slider::new(&mut f.count, 2..=max).integer())
    });
    let max_gap = f.max_lid_offset(body);
    let min_gap = f.min_lid_offset();
    f.offset = f.offset.clamp(min_gap, max_gap);
    number(
        ui,
        tr!("assembly.lid_end"),
        &mut f.offset,
        min_gap,
        max_gap,
        " mm",
    );
    a.options.lid_count = f.count;
    a.options.lid_gap = f.offset;
    let c = Palette::for_ui(ui);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 100.), Sense::hover());
    let p = ui.painter_at(r);
    panel(&p, r, Surfaces::for_ui(ui).report, c.border, 8);
    let board = r.shrink2(vec2(20., 35.));
    p.rect_filled(board, 2, Color32::from_rgb(187, 134, 80));
    let scale = board.width() / span as f32;
    for x in f.lid_centers(body) {
        let mm = (x - body.lo.x) * 1000.;
        let center = pos2(board.left() + mm as f32 * scale, board.center().y);
        panel(
            &p,
            Rect::from_center_size(center, vec2(f.size() as f32 * scale, 21.)),
            c.surface,
            c.accent,
            2,
        );
        p.vline(
            center.x,
            board.top() - 7.0..=board.bottom(),
            Stroke::new(1., c.accent),
        );
        txt(
            &p,
            center - vec2(0., 32.),
            Align2::CENTER_CENTER,
            format!("{mm:.0}"),
            11.,
            c.ink,
        );
    }
    txt(
        &p,
        r.center_bottom() - vec2(0., 15.),
        Align2::CENTER_CENTER,
        format!("{span:.0} mm"),
        11.,
        c.muted,
    );
    ui.text_weak(tr!("assembly.lid_even"));
}
fn drilling(ui: &mut egui::Ui, m: &Model, a: &mut State) {
    let f = &mut a.draft;
    a.options.lid_face = a.options.lid_face.min(1);
    ui.columns(2, |cols| {
        for (i, col) in cols.iter_mut().enumerate() {
            let label = if i == 0 {
                name(m, f.part)
            } else {
                name(m, f.support.unwrap_or_default())
            };
            if action(col, label, a.options.lid_face == i) {
                a.options.lid_face = i;
                a.options.lid_model = false
            }
        }
    });
    let face = if a.options.lid_face == 0 {
        tr!("assembly.lid_under")
    } else {
        tr!("assembly.lid_top")
    };
    ui.text_weak(format!("{face} · {}", tr!("assembly.holes", 2 * f.count)));
    heading_row(ui, tr!("assembly.ops"));
    stat(ui, tr!("joinery.diameter"), "2 mm");
    stat(ui, tr!("router.depth"), "8 mm");
    stat(ui, tr!("assembly.lid_from"), "6 mm");
    if !a.lid_saved {
        ui.checkbox(&mut f.drill, tr!("assembly.drill"));
        a.options.lid_drill = f.drill;
    }
    if f.drill {
        ui.text_weak(tr!("assembly.lid_follow"));
    }
    ui.text_weak(tr!("assembly.check"));
}
fn review(ui: &mut egui::Ui, m: &Model, a: &mut State) {
    playback(ui, a);
    if !a.lid_saved {
        heading_row(ui, tr!("assembly.clearance"));
        if let Some(b) = a.draft.bounds(m, a.draft.part) {
            stat(
                ui,
                tr!("assembly.lid_space"),
                format!("{} mm", a.draft.overhead_mm(b)),
            );
        }
        if ui
            .checkbox(&mut a.options.lid_shelf, tr!("assembly.lid_shelf"))
            .changed()
        {
            a.playing = false;
            a.position = a.end();
        }
        if let Some((angle, obstacle)) = a.contact() {
            let part = if obstacle == 0 {
                tr!("assembly.shelf")
            } else {
                name(m, obstacle)
            };
            notice(
                ui,
                true,
                format!("{} · {part} · {:.1}°", tr!("assembly.contact"), angle),
            );
            ui.text_weak(tr!("assembly.stop"));
            let limit = angle.floor() - 2.;
            if limit >= 1. && action(ui, &tr!("assembly.lid_limit", limit), false) {
                a.draft.limit = limit;
                a.options.lid_limit = limit;
                a.position = limit;
                a.playing = false;
            }
        } else {
            notice(ui, false, tr!("assembly.clear"));
        }
    }
}
impl BenchUpApp {
    pub(super) fn lid_setup(&mut self, ui: &mut egui::Ui) {
        let m = &self.doc.model;
        let curr = &self.general_settings.stock.currency;
        let a = &mut self.assembly;
        if !a.draft.lid {
            return;
        }
        if a.picker.is_some() {
            panels::picking(ui, m, a);
            return;
        }
        if a.show_pattern() {
            drilling(ui, m, a);
            return;
        }
        let step = a.options.lid_step.min(3);
        let mut inspect = None;
        if !a.lid_saved {
            ui.text_weak(
                [
                    tr!("assembly.pick_description"),
                    tr!("assembly.lid_place"),
                    tr!("assembly.lid_faces"),
                    tr!("assembly.lid_try"),
                ][step as usize],
            );
            ui.add_space(5.);
        }
        if a.lid_saved || step == 3 {
            review(ui, m, a);
            heading_row(ui, tr!("assembly.hardware"));
            let f = &a.draft;
            stat(ui, tr!("assembly.support"), panels::panel_name(f.front));
            stat(
                ui,
                tr!("assembly.hinges"),
                format!("{} × {}", f.count, finish(f)),
            );
            stat(ui, tr!("assembly.limit"), format!("{}°", f.limit));
            stat(
                ui,
                tr!("assembly.mount"),
                if f.drill { f.count * 4 } else { 0 },
            );
            stat(ui, tr!("assembly.cost"), cost(curr, f.cost()));
        } else {
            match step {
                0 => opening(ui, m, a),
                1 => placement(ui, m, a, curr),
                _ => drilling(ui, m, a),
            }
        }
        ui.add_space(6.);
        let valid = a.draft.layout(m).is_ok();
        if let Some(msg) = a.error {
            notice(ui, true, msg)
        } else if !valid {
            notice(
                ui,
                true,
                if a.draft.support.is_none() {
                    tr!("assembly.lid_none")
                } else {
                    tr!("assembly.invalid")
                },
            )
        }
        if a.lid_saved {
            if let Some(&hole) = a.draft.holes.first()
                && action(ui, tr!("assembly.view"), false)
            {
                inspect = Some(hole)
            }
            if action(ui, tr!("assembly.lid_remove"), false) {
                a.dialog = a.active.map(Dialog::Remove)
            }
        }
        if let Some(id) = inspect {
            self.switch_main_section(MainSection::Shaping, ui.ctx());
            self.set_tool(Tool::Select);
            self.inspect_drill(id, ui.ctx());
        }
    }
}
