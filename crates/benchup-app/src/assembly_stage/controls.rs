//! Fitting selectors, placement diagrams and the three inspector modes.
use super::*;
#[path = "catalog.rs"]
pub(super) mod catalog;
#[path = "handle.rs"]
mod handle;
#[path = "lid.rs"]
pub(super) mod lid;
#[path = "list.rs"]
mod list;
#[path = "panels.rs"]
pub(super) mod panels;
#[path = "preview.rs"]
pub(super) mod preview;
#[path = "wizard.rs"]
pub(super) mod wizard;
use Kind::{Hinge, Pins, Pull, Slide};
use egui::{StrokeKind, pos2, vec2};

#[derive(Clone)]
pub(super) enum Dialog {
    Add,
    Remove(u64),
    Edit(wizard::Wizard),
}

#[derive(Clone, Copy)]
pub(super) enum Symbol {
    Catalog(Kind, bool),
    BoxHinge(bool),
    Motion,
    Play,

    Knob,
    Arrow,
}

pub(super) fn symbol(p: &egui::Painter, c: Pos2, size: f32, what: Symbol, color: Color32) {
    let xy = |x: f32, y: f32| c + vec2(x - 12., y - 12.) * (size / 24.);
    let stroke = Stroke::new((size / 17.).clamp(1., 1.7), color);
    let path = |pts: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            pts.iter().map(|&(x, y)| xy(x, y)).collect(),
            stroke,
        ));
    };
    let line = |x, y, u, v| {
        p.line_segment([xy(x, y), xy(u, v)], stroke);
    };
    match what {
        Symbol::Catalog(kind, alt) => catalog::metal_art(p, c, size, kind, alt),
        Symbol::BoxHinge(steel) => {
            let face = if steel {
                Color32::from_rgb(206, 215, 218)
            } else {
                Color32::from_rgb(242, 201, 118)
            };
            let side = if steel {
                Color32::from_rgb(110, 124, 133)
            } else {
                Color32::from_rgb(150, 101, 46)
            };
            for pts in [
                [(1., 5.), (13., 2.), (13., 12.), (1., 15.)],
                [(1., 15.), (13., 12.), (23., 17.), (11., 21.)],
            ] {
                p.add(egui::Shape::convex_polygon(
                    pts.map(|(x, y)| xy(x, y)).to_vec(),
                    face,
                    Stroke::new(1., side),
                ));
            }
            p.line_segment([xy(1., 15.), xy(13., 12.)], Stroke::new(2., side));
            for (x, y) in [(4., 10.), (10., 8.), (9., 17.), (15., 15.)] {
                p.circle_filled(xy(x, y), size / 22., side);
            }
        }
        Symbol::Motion => {
            path(&[(2., 20.), (2., 3.), (19., 15.)]);
            line(2., 20., 22., 20.);
            line(2., 20., 10., 11.);
            path(&[(14., 16.), (20., 16.), (21., 10.)]);
        }
        Symbol::Play => path(&[(6., 3.), (19., 12.), (6., 21.), (6., 3.)]),
        Symbol::Knob => {
            for (corners, tint) in [
                (
                    [(8., 11.), (16., 11.), (16., 17.), (12., 20.), (8., 17.)],
                    0xb68136,
                ),
                (
                    [(2., 8.), (12., 12.), (12., 16.), (2., 12.), (2., 8.)],
                    0xc68b36,
                ),
                (
                    [(12., 12.), (22., 8.), (22., 12.), (12., 16.), (12., 12.)],
                    0xa97732,
                ),
                (
                    [(2., 8.), (12., 4.), (22., 8.), (12., 12.), (2., 8.)],
                    0xf3c579,
                ),
            ] {
                p.add(egui::Shape::convex_polygon(
                    corners.into_iter().map(|(x, y)| xy(x, y)).collect(),
                    Color32::from_rgb((tint >> 16) as u8, (tint >> 8) as u8, tint as u8),
                    Stroke::NONE,
                ));
            }
        }
        Symbol::Arrow => path(&[(9., 5.), (15., 12.), (9., 19.)]),
    }
}

pub(super) fn txt(
    p: &egui::Painter,
    at: Pos2,
    anchor: Align2,
    text: impl ToString,
    size: f32,
    color: Color32,
) {
    p.text(
        at,
        anchor,
        text.to_string(),
        FontId::proportional(size),
        color,
    );
}
pub(super) fn panel(p: &egui::Painter, r: Rect, fill: Color32, border: Color32, round: u8) {
    p.rect(r, round, fill, Stroke::new(1., border), StrokeKind::Inside);
}
fn hit(ui: &mut egui::Ui, size: Vec2, name: &str) -> (Rect, egui::Response) {
    let (r, res) = ui.allocate_exact_size(size, Sense::click());
    res.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    (r, res.on_hover_cursor(egui::CursorIcon::PointingHand))
}
fn action(ui: &mut egui::Ui, name: &str, primary: bool) -> bool {
    let c = Palette::for_ui(ui);
    let mut btn =
        egui::Button::new(RichText::new(name).color(if primary { c.surface } else { c.ink }))
            .corner_radius(7);
    if primary {
        btn = btn.fill(c.ink).stroke(Stroke::NONE);
    }
    ui.add_sized(vec2(ui.available_width(), 32.), btn.wrap())
        .clicked()
}
fn cost(currency: &str, value: f64) -> String {
    let prefix = match currency::code(currency) {
        "USD" => "$".into(),
        "EUR" => "€".into(),
        "GBP" => "£".into(),
        code => format!("{code} "),
    };
    format!("{prefix}{}", currency::format_value(currency, value))
}
pub(super) fn name(m: &Model, id: u64) -> &str {
    m.objects.get(&id).map_or("—", |o| o.name.as_str())
}
pub(super) fn product(f: &Fitting) -> (&str, String) {
    if let Some(spec) = &f.spec {
        return (
            &spec.name,
            format!(
                "{} · {}{}",
                spec.finish,
                if f.kind == Pull && !f.knob {
                    f.spacing
                } else {
                    spec.size
                },
                catalog::Family::of(f).suffix()
            ),
        );
    }
    let (name, spec) = f.product().split_once(" · ").unwrap_or((f.product(), ""));
    let detail = match f.kind {
        Hinge => format!("{spec} · {}", tr!("assembly.soft")),
        Pull => format!("{} mm", f.spacing),
        _ => spec.to_owned(),
    };
    (name, detail)
}
fn badge(p: &egui::Painter, at: Pos2, warn: bool) {
    let ink = if warn {
        Color32::from_rgb(193, 134, 30)
    } else {
        Color32::from_rgb(72, 141, 102)
    };
    p.circle_filled(at, 9., ink.gamma_multiply(0.14));
    if warn {
        txt(p, at, Align2::CENTER_CENTER, "!", 13., ink);
    } else {
        p.add(egui::Shape::line(
            vec![at + vec2(-4., 0.), at + vec2(-1., 3.), at + vec2(4., -3.)],
            Stroke::new(1.2, ink),
        ));
    }
}
fn row(ui: &mut egui::Ui, ic: Symbol, t: &str, detail: &str) -> bool {
    let c = Palette::for_ui(ui);
    let (r, res) = hit(ui, vec2(ui.available_width(), 41.), t);
    let p = ui.painter_at(r);
    if res.hovered() {
        p.rect_filled(r, 7, c.hovered);
    }
    symbol(&p, r.left_center() + vec2(24., 0.), 39., ic, c.muted);
    let x = r.left() + 51.;
    let labels = p.with_clip_rect(Rect::from_min_max(pos2(x, r.top()), r.max - vec2(27., 0.)));
    txt(
        &labels,
        pos2(x, r.center().y - 9.),
        Align2::LEFT_CENTER,
        t,
        13.,
        c.ink,
    );
    txt(
        &labels,
        pos2(x, r.center().y + 9.),
        Align2::LEFT_CENTER,
        detail,
        11.5,
        c.muted,
    );
    symbol(
        &p,
        r.right_center() - vec2(15., 0.),
        14.,
        Symbol::Arrow,
        c.muted,
    );
    res.on_hover_text(t).clicked()
}
fn notice(ui: &mut egui::Ui, warn: bool, text: impl Into<String>) {
    // Constrain the message before measuring it. A single unwrapped warning
    // otherwise widens the dock and all the actions that follow it.
    let mut row = InspectorTable::new(ui.available_width(), [Column::fixed(19.), Column::flex(1.)])
        .row_height(19.);
    let text = RichText::new(text.into()).size(12.5).strong();
    row.row(ui, ui.next_auto_id(), |column, cell| {
        if column == 0 {
            let (r, _) = cell.allocate_exact_size(Vec2::splat(19.), Sense::hover());
            badge(cell.painter(), r.center(), warn);
        } else {
            cell.add(crate::natural_text::Label::new(text.clone()).wrap());
        }
    });
}
fn placement(ui: &mut egui::Ui, m: &Model, f: &mut Fitting) {
    let c = Palette::for_ui(ui);
    if f.kind == Hinge {
        hinge_placement(ui, f);
    } else if f.kind == Pull {
        handle::controls(ui, m, f);
        handle::diagram(ui, m, f);
        return;
    } else {
        number(ui, tr!("app.offset"), &mut f.offset, 4., 2000., " mm");
    }
    let Some(b) = f.bounds(m, f.part) else { return };
    let len = 1000.
        * match f.kind {
            Hinge => b.hi.z - b.lo.z,
            _ => b.hi.y - b.lo.y,
        };
    let (l, h, n) = match f.kind {
        Hinge => (f.top, f.bottom, f.count),
        _ => (f.offset, f.offset, 2),
    };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 88.), Sense::hover());
    let p = ui.painter_at(r);
    panel(&p, r, Surfaces::for_ui(ui).report, c.border, 8);
    let board = Rect::from_min_max(r.min + vec2(21., 40.), r.max - vec2(21., 15.));
    panel(
        &p,
        board,
        Color32::from_rgb(222, 181, 130),
        Color32::from_rgb(159, 113, 75),
        1,
    );
    txt(
        &p,
        board.center_top() - vec2(0., 16.),
        Align2::CENTER_CENTER,
        format!("{len:.0} mm"),
        11.5,
        c.muted,
    );
    // An impossible pattern has no meaningful mounting centers. Keep the
    // board dimension legible even when both offsets exceed the part length.
    if l < 0. || h < 0. || l + h >= len {
        return;
    }
    let mark = |d: f64| board.left() + (d / len).clamp(0., 1.) as f32 * board.width();
    for (x, v, edge) in [
        (mark(l), l, board.left()),
        (mark(len - h), h, board.right()),
    ] {
        let y = board.top() - 17.;
        p.add(egui::Shape::line(
            vec![
                pos2(x, board.center().y),
                pos2(x, y),
                pos2(edge, y),
                pos2(edge, board.top()),
            ],
            Stroke::new(1., c.muted),
        ));
        txt(
            &p,
            pos2((x + edge) / 2., y - 9.),
            Align2::CENTER_CENTER,
            format!("{v:.0}"),
            11.,
            c.ink,
        );
    }
    for i in 0..n {
        p.circle(
            pos2(
                mark(l + (len - h - l) * i as f64 / (n - 1) as f64),
                board.center().y,
            ),
            7.5,
            c.surface,
            Stroke::new(1.4, c.accent),
        );
    }
}

fn drilling(ui: &mut egui::Ui, m: &Model, f: &Fitting) {
    let Ok(layout) = f.layout(m) else {
        ui.text_weak(tr!("assembly.invalid"));
        return;
    };
    let mut rows: Vec<(&str, usize, f64, Option<f64>)> = vec![];
    for b in &layout.bores {
        let t = if f.kind == Hinge {
            if b.diameter == 35. {
                tr!("assembly.cup")
            } else if b.part == f.part {
                tr!("assembly.cupscrews")
            } else {
                tr!("assembly.platescrews")
            }
        } else if b.part == f.part {
            label(f.kind)
        } else {
            tr!("assembly.panel")
        };
        if let Some(r) = rows
            .iter_mut()
            .find(|r| r.0 == t && r.2 == b.diameter && r.3 == b.depth)
        {
            r.1 += 1;
        } else {
            rows.push((t, 1, b.diameter, b.depth));
        }
    }
    let mut table = InspectorTable::new(
        ui.available_width(),
        [
            Column::flex(2.),
            Column::fixed(54.),
            Column::fixed(29.),
            Column::flex(1.),
        ],
    )
    .striped();
    table.header(
        ui,
        [
            tr!("assembly.feature"),
            tr!("estimate_pdf.quantity"),
            "Ø",
            tr!("router.depth"),
        ],
    );
    for (i, (t, n, d, h)) in rows.iter().enumerate() {
        let cols = [
            t.to_string(),
            n.to_string(),
            d.to_string(),
            h.map_or_else(|| tr!("drill.through").to_string(), |n| n.to_string()),
        ];
        table.row(ui, i, |col, ui| {
            ui.text_label(&cols[col]);
        });
    }
    ui.add_space(5.);
    if let Some(b) = f.bounds(m, f.part)
        && f.kind == Hinge
    {
        let left = ((b.hi.y - b.lo.y) * 1000. - 13.).round() as i32;
        notice(ui, left <= 0, tr!("assembly.backing", left));
    }
    ui.text_weak(tr!("assembly.check"));
}
fn motion_controls(ui: &mut egui::Ui, a: &mut State) {
    let f = &mut a.draft;
    let unit = unit(f);
    let before = f.limit;
    let max = f.max_travel();
    if max == 0. {
        ui.text_weak(tr!("grid_menu.fixed"));
        return;
    }
    let reduced = if f.kind == Hinge { 90. } else { 200. };
    let describe = |v| {
        if v == max {
            format!("{} · {max}{unit}", tr!("assembly.full"))
        } else if v == 90. && unit == "°" {
            tr!("assembly.clips").to_string()
        } else {
            format!("{v}{unit}")
        }
    };
    InspectorTable::new(ui.available_width(), [Column::flex(1.), Column::flex(2.)]).field(
        ui,
        "travel",
        tr!("assembly.limit"),
        |ui| {
            egui::ComboBox::from_id_salt("travel_limit")
                .width(ui.available_width())
                .selected_text(describe(before))
                .show_ui(ui, |ui| {
                    for v in [max, reduced].into_iter().filter(|v| *v <= max) {
                        ui.selectable_value(&mut f.limit, v, describe(v));
                    }
                })
                .response
        },
    );
    if before != f.limit {
        a.position = a.position.min(f.limit);
        a.playing = false;
    }
    playback(ui, a);
}
fn playback(ui: &mut egui::Ui, a: &mut State) {
    let c = Palette::for_ui(ui);
    let unit = unit(&a.draft);
    let end = a.end();
    ui.horizontal(|ui| {
        let (r, res) = hit(
            ui,
            Vec2::splat(31.),
            if a.playing {
                tr!("assembly.pause")
            } else {
                tr!("assembly.play")
            },
        );
        panel(
            ui.painter(),
            r,
            if res.hovered() {
                c.hovered
            } else {
                Color32::TRANSPARENT
            },
            c.border,
            7,
        );
        if a.playing {
            for x in [-3., 3.] {
                ui.painter().vline(
                    r.center().x + x,
                    r.center().y - 6.0..=r.center().y + 6.,
                    Stroke::new(2., c.ink),
                );
            }
        } else {
            symbol(ui.painter(), r.center(), 16., Symbol::Play, c.ink);
        }
        if res.clicked() {
            if !a.playing {
                a.closing = a.draft.lid && a.position >= end;
            }
            if a.position >= end && !a.closing {
                a.position = 0.;
            }
            a.playing = !a.playing;
        }
        let w = (ui.available_width() - 63.).max(40.);
        let (r, res) = ui.allocate_exact_size(vec2(w, 26.), Sense::click_and_drag());
        if (res.clicked() || res.dragged())
            && let Some(pt) = res.interact_pointer_pos()
        {
            a.playing = false;
            a.position = (((pt.x - r.left()) / w).clamp(0., 1.) as f64 * a.draft.limit).min(end);
        }
        let x = r.left() + w * (a.position / a.draft.limit.max(1.)) as f32;
        let p = ui.painter();
        let track = Rect::from_center_size(r.center(), vec2(w, 7.));
        p.rect_filled(track, 4, c.border);
        p.rect_filled(
            Rect::from_min_max(track.min, pos2(x, track.bottom())),
            4,
            c.accent,
        );
        p.circle_filled(pos2(x, r.center().y), 7., c.accent);
        ui.text_label(format!("{:.0}{unit}", a.position));
    });
    let w = (ui.available_width() - 4.) / 3.;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.;
        for (t, v) in [
            (tr!("assembly.closed"), 0.),
            (tr!("assembly.half"), a.draft.limit * 0.5),
            (tr!("assembly.open"), end),
        ] {
            if ui.add_sized(vec2(w, 30.), egui::Button::new(t)).clicked() {
                a.playing = false;
                a.position = v.min(end);
            }
        }
    });
    ui.checkbox(&mut a.options.path, tr!("assembly.path"));
}
fn clearance(ui: &mut egui::Ui, a: &State) {
    let c = Palette::for_ui(ui);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 176.), Sense::hover());
    let p = ui.painter_at(r);
    panel(&p, r, Surfaces::for_ui(ui).report, c.border, 8);
    let wood = Color32::from_rgb(197, 151, 105);
    let rail = Stroke::new(6., wood);
    let start = r.min + vec2(r.width() * 0.30, 27.);
    let end = pos2(r.right() - 21., start.y);
    if a.draft.kind == Hinge {
        let len = 126_f32.min(r.width() * 0.57);
        let at = |deg: f64| start + Vec2::angled(deg.to_radians() as f32) * len;
        let theta = a.position;
        let mut points = vec![start];
        for i in 0..=40 {
            points.push(at(a.end() * i as f64 / 40.));
        }
        p.add(egui::Shape::convex_polygon(
            points.clone(),
            c.accent.gamma_multiply(0.075),
            Stroke::NONE,
        ));
        p.add(egui::Shape::line(
            points[1..].to_vec(),
            Stroke::new(1., c.accent),
        ));
        p.rect_filled(Rect::from_min_max(start - vec2(0., 17.), end), 0, wood);
        p.line_segment([start, at(theta)], rail);
        p.circle_filled(start, 3., c.accent);
        let grip =
            at(theta).lerp(start, 0.1) + Vec2::angled(theta.to_radians() as f32).rot90() * 8.;
        p.circle_filled(grip, 3.5, c.accent);
        if let Some(sc) = &a.scene
            && let (Some(wall), Some(pull), Some(b)) = (sc.obstacle, sc.pull, sc.body)
            && a.draft.front == 0
            && !a.draft.right
        {
            let gap = pull
                .corners()
                .into_iter()
                .map(|p| a.draft.motion(b, theta).transform_point3(p).x - wall.hi.x)
                .fold(f64::INFINITY, f64::min);
            let x = start.x + len * ((wall.hi.x - b.lo.x) / (b.hi.x - b.lo.x)) as f32;
            p.vline(
                x,
                r.top() + 10.0..=r.bottom() - 10.,
                Stroke::new(8., c.border),
            );
            txt(
                &p,
                r.right_bottom() - vec2(20., 39.),
                Align2::RIGHT_CENTER,
                format!("{:.0} mm", (gap * 1000.).max(0.)),
                15.,
                c.ink,
            );
            txt(
                &p,
                r.right_bottom() - vec2(20., 20.),
                Align2::RIGHT_CENTER,
                tr!("assembly.clearance"),
                11.,
                c.muted,
            );
        }
    } else {
        let box_rect =
            Rect::from_center_size(r.center() - vec2(0., 37.), vec2(r.width() * 0.60, 79.));
        p.add(egui::Shape::line(
            vec![
                box_rect.left_bottom(),
                box_rect.left_top(),
                box_rect.right_top(),
                box_rect.right_bottom(),
            ],
            rail,
        ));
        let drawer = box_rect.shrink(8.).translate(vec2(
            0.,
            (a.position / a.draft.max_travel().max(1.)) as f32 * 78.,
        ));
        panel(&p, drawer, wood.gamma_multiply(0.50), wood, 0);
        p.line_segment([drawer.left_bottom(), drawer.right_bottom()], rail);
    }
}
fn conflict_label(a: &State, m: &Model) -> Option<String> {
    let (n, id) = a.contact()?;
    if a.draft.kind == Hinge
        && name(m, id) == tr!("assembly.wall")
        && a.scene.as_ref()?.pull.is_some()
    {
        Some(tr!("assembly.wallhit", n.round() as i32))
    } else {
        Some(format!(
            "{} · {:.1}{} · {}",
            tr!("assembly.contact"),
            n,
            unit(&a.draft),
            name(m, id)
        ))
    }
}
impl SectionContents<Section> for BenchUpApp {
    fn stage_sidebars_open(&self) -> bool {
        self.inspector
    }
    fn pane_placeholder(
        &self,
        section: Section,
    ) -> Option<crate::empty_state::EmptyState<'static>> {
        (section == Section::Editor && self.assembly.draft.part == 0).then(|| {
            crate::empty_state::EmptyState::new(
                tr!("app.nothing_selected"),
                tr!("assembly.select_or_add"),
            )
        })
    }
    fn stage_visibility(&self) -> (Mode, bool, bool, bool) {
        let a = &self.assembly;
        (
            a.options.mode,
            a.draft.lid,
            a.draft.part == 0,
            a.draft.kind == Pull,
        )
    }
    fn sidebar_list(&self, section: Section) -> Option<sidebar::SidebarList<Self>> {
        (section == Section::Parts
            && self.doc.model.fittings.len() > 5
            && !self.assembly.pending(&self.doc.model))
        .then(|| {
            sidebar::SidebarList::new(section, self.doc.model.fittings.len(), |app: &mut Self| {
                app.parts_search_input()
            })
        })
    }
    fn section_count(&self, section: Section) -> Option<usize> {
        (section == Section::List).then(|| {
            self.assembly
                .bill(&self.doc.model)
                .iter()
                .map(|r| r.1)
                .sum()
        })
    }
    fn context_title(&self, section: Section) -> Option<String> {
        let f = &self.assembly.draft;
        match section {
            Section::Editor if self.assembly.show_pattern() => Some(tr!("assembly.ops").into()),
            Section::LidSetup if self.assembly.show_pattern() => Some(tr!("assembly.ops").into()),
            Section::LidSetup if self.assembly.picker.is_some() => {
                Some(tr!("assembly.support").into())
            }
            Section::LidSetup => Some(
                if self.assembly.lid_saved {
                    name(&self.doc.model, f.part)
                } else {
                    lid::heading(self.assembly.options.lid_step)
                }
                .into(),
            ),
            Section::Mounting => Some(tr!("assembly.linked").into()),
            Section::Check if f.kind == Pull => Some(tr!("assembly.drilling").into()),
            Section::Editor if f.part != 0 => Some(name(&self.doc.model, f.part).into()),
            Section::Motion => Some(
                if f.kind == Hinge {
                    tr!("assembly.opening")
                } else {
                    tr!("assembly.travel")
                }
                .into(),
            ),
            _ => None,
        }
    }
    fn section_header_note(&mut self, _: &egui::Context, section: Section) -> Option<String> {
        let f = &self.assembly.draft;
        match section {
            Section::LidSetup if self.assembly.picker.is_some() || self.assembly.show_pattern() => {
                None
            }
            Section::Editor if self.assembly.show_pattern() || f.part == 0 => None,
            Section::LidSetup => Some(if self.assembly.lid_saved {
                tr!("start.saved").into()
            } else {
                tr!("assembly.lid_step", self.assembly.options.lid_step + 1)
            }),
            Section::Editor => Some(
                match f.kind {
                    Hinge => tr!("assembly.swing"),
                    Slide => tr!("assembly.slide"),
                    _ => tr!("grid_menu.fixed"),
                }
                .into(),
            ),
            Section::Placement if f.kind == Hinge => Some(
                if f.right {
                    tr!("assembly.rightedge")
                } else {
                    tr!("assembly.leftedge")
                }
                .into(),
            ),
            Section::Mounting => f
                .layout(&self.doc.model)
                .ok()
                .map(|l| tr!("assembly.holes", l.bores.len())),
            Section::Operations => Some("mm".into()),
            Section::Total => Some(cost(
                &self.general_settings.stock.currency,
                self.doc.model.hardware_cost(&BTreeSet::new()),
            )),
            _ => None,
        }
    }
    fn section_header_action(&mut self, ui: &mut egui::Ui, _: Section, r: Rect) {
        if self.assembly.picker.is_none() && !self.assembly.pending(&self.doc.model) {
            self.hardware_library(ui, r);
        }
    }
    fn section_contents(&mut self, ui: &mut egui::Ui, section: Section, _: bool) {
        // A custom stack keeps its normal section header and scroll behavior.
        if let Some(placeholder) = self.pane_placeholder(section) {
            placeholder.show(ui);
            return;
        }
        let m = &self.doc.model;
        let a = &mut self.assembly;
        let curr = &self.general_settings.stock.currency;
        workshop_controls::controls(ui);

        let mut inspect = None;
        if a.picker.is_some() && section != Section::LidSetup {
            ui.disable();
        }
        match section {
            Section::Guide => {
                if a.draft.lid {
                    lid::guide(ui, a)
                }
                return;
            }
            Section::LidSetup => {
                self.lid_setup(ui);
                self.configuration_actions(ui);
                return;
            }
            Section::Parts => {
                self.assembly_list(ui);
                return;
            }
            Section::List => {
                let rows = a.bill(m);
                for (title, n, price) in rows {
                    lid::stat(ui, &format!("{n} × {title}"), cost(curr, n as f64 * price));
                }
                if action(ui, tr!("assembly.manage"), false) {
                    self.general_settings.section = settings::Section::Hardware;
                    self.settings_open = true;
                }
            }
            _ if m.objects.is_empty() => return,
            Section::Editor => {
                list::inspector(ui, a);
                self.configuration_actions(ui);
                return;
            }
            Section::Placement => {
                let old = a.draft.clone();
                if a.draft.kind == Pull {
                    if a.pending(m) {
                        handle::placement(ui, m, &mut a.draft);
                    } else {
                        list::handle_summary(ui, m, &a.draft);
                    }
                } else {
                    placement(ui, m, &mut a.draft);
                }
                if a.draft != old {
                    a.error = None;
                }
            }
            Section::Check => {
                if a.draft.kind == Pull {
                    if a.pending(m)
                        && ui
                            .checkbox(&mut a.draft.drill, tr!("assembly.drill"))
                            .changed()
                    {
                        a.options.drill = a.draft.drill;
                    }
                    let n = if a.draft.drill {
                        a.draft.layout(m).map_or(0, |l| l.bores.len())
                    } else {
                        0
                    };
                    lid::stat(ui, tr!("assembly.linked"), n);
                    if action(ui, tr!("assembly.view_plan"), false) {
                        a.options.mode = Mode::Mounting;
                    }
                    return;
                }
                let f = &a.draft;
                if let Some(e) = a.error {
                    notice(ui, true, e);
                } else if let Ok(layout) = f.layout(m) {
                    if let Some(b) = f.bounds(m, f.part)
                        && f.kind == Hinge
                    {
                        let thickness = ((b.hi.y - b.lo.y) * 1000.).round() as i32;
                        if thickness > 13 {
                            notice(ui, false, tr!("assembly.cupsfit", thickness));
                        } else {
                            notice(ui, true, tr!("assembly.invalid"));
                        }
                    } else if !layout.bores.is_empty() {
                        notice(ui, false, tr!("assembly.fits"));
                    }
                } else {
                    notice(ui, true, tr!("assembly.invalid"));
                }
                if let Some(msg) = conflict_label(a, m) {
                    notice(ui, true, msg);
                }
            }
            Section::Mounting => {
                if a.pending(m)
                    && ui
                        .checkbox(&mut a.draft.drill, tr!("assembly.drill"))
                        .changed()
                {
                    a.options.drill = a.draft.drill;
                }
                let f = &a.draft;
                list::sheet_controls(ui, m, f, &mut a.options.face);
                if a.active.and_then(|k| m.fittings.get(&k)) == Some(f)
                    && let Some(&h) = f.holes.first()
                    && action(ui, tr!("assembly.view"), false)
                {
                    inspect = Some(h);
                }
                if let Some(e) = a.error {
                    notice(ui, true, e);
                }
            }
            Section::Operations => drilling(ui, m, &a.draft),
            Section::Next => {
                if action(ui, tr!("assembly.adjust_placement"), false) {
                    a.options.mode = Mode::Hardware;
                }
            }
            Section::Motion => motion_controls(ui, a),
            Section::Clearance => {
                if a.draft.max_travel() > 0. {
                    clearance(ui, a);
                }
                if let Some(msg) = conflict_label(a, m) {
                    notice(ui, true, msg);
                    ui.text_weak(tr!("assembly.stop"));
                    if a.draft.kind == Hinge
                        && a.end() > 90.
                        && ui.button(tr!("assembly.restrict")).clicked()
                    {
                        a.draft.limit = 90.;
                        a.position = 90.;
                    }
                } else {
                    notice(ui, false, tr!("assembly.clear"));
                }
                if let Some(e) = a.error {
                    notice(ui, true, e);
                }
            }
            Section::Total => {
                if action(ui, tr!("assembly.manage"), true) {
                    self.general_settings.section = settings::Section::Hardware;
                    self.settings_open = true;
                }
            }
        }
        if let Some(id) = inspect {
            self.switch_main_section(MainSection::Shaping, ui.ctx());
            self.set_tool(Tool::Select);
            self.inspect_drill(id, ui.ctx());
        }
    }
}

impl BenchUpApp {
    // Configuration steps and motion limits are still adjustable directly
    // in the inspector. Keep their actions next to the controls being edited.
    fn configuration_actions(&mut self, ui: &mut egui::Ui) {
        let a = &self.assembly;
        let model = &self.doc.model;
        let Some(owner) = a.active else { return };
        if !a.pending(model) || a.picker.is_some() {
            return;
        }
        let valid = a.status(model) == FittingStatus::Modified
            && a.draft.layout(model).is_ok()
            && (!a.draft.lid || a.contact().is_none());
        let (apply, cancel) = ui.columns(2, |cols| {
            let apply = cols[0]
                .add_enabled_ui(valid, |ui| action(ui, tr!("common.apply"), true))
                .inner;
            (apply, action(&mut cols[1], tr!("common.cancel"), false))
        });
        if cancel {
            self.cancel_fitting();
        } else if apply {
            let draft = a.draft.clone();
            self.commit_fitting(ui.ctx(), Some(owner), &draft, false);
        }
    }

    pub(in crate::app) fn hardware_export_menu_item(&mut self, ui: &mut egui::Ui) {
        let rows = self.assembly.bill(&self.doc.model);
        if !rows.is_empty()
            && ui.button(tr!("assembly.csv")).menu_activated()
            && !self.project.blocked()
        {
            self.project.pending = Some(crate::project_files::export_hardware(
                ui.ctx(),
                &self.doc.name,
                csv(&rows, currency::code(&self.general_settings.stock.currency)),
            ));
            ui.close();
        }
    }

    pub(super) fn assembly_dialog(&mut self, ctx: &egui::Context) {
        // Settings is drawn after this stage, on its own modal layer.
        let Some(dialog) = self.assembly.dialog.take() else {
            return;
        };
        match dialog {
            Dialog::Add => self.add_dialog(ctx),
            Dialog::Remove(id) => self.remove_dialog(ctx, id),
            Dialog::Edit(w) => self.fitting_wizard(ctx, w),
        }
    }
}
