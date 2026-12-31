//! Shared support choices for the viewport and the fitting wizard.
use super::*;
#[derive(Clone)]
pub(in crate::app::assembly_stage) struct Wall {
    pub(in crate::app::assembly_stage) id: u64,
    pub(in crate::app::assembly_stage) edge: u8,
    pub(in crate::app::assembly_stage) anchor: DVec3,
    pub(super) dims: String,
}
pub(in crate::app::assembly_stage) fn panel_name(edge: u8) -> &'static str {
    match edge {
        0 => tr!("assembly.back_panel"),
        2 => tr!("assembly.front_panel"),
        1 => tr!("assembly.lpanel"),
        _ => tr!("assembly.rpanel"),
    }
}
impl Wall {
    fn from_part(m: &Model, f: &Fitting) -> Option<Self> {
        let id = f.support?;
        let b = f.bounds(m, id)?;
        let size = (b.hi - b.lo) * 1000.;
        Some(Self {
            id,
            edge: f.front,
            anchor: f.frame() * DVec3::new(b.center().x, b.center().y, b.hi.z),
            dims: format!("{:.0} × {:.0} × {:.0} mm", size.x, size.z, size.y),
        })
    }
}
pub(super) fn choices(m: &Model, f: &Fitting) -> Vec<Wall> {
    let mut copy = f.clone();
    let mut walls = vec![];
    for edge in [0, 2, 1, 3] {
        copy.offset = f.offset;
        copy.count = f.count;
        copy.lid_edge(m, edge);
        if let Some(wall) = Wall::from_part(m, &copy)
            && copy.layout(m).is_ok()
        {
            walls.push(wall)
        }
    }
    walls
}
#[derive(Default)]
pub(in crate::app::assembly_stage) struct Picker {
    pub(in crate::app::assembly_stage) walls: Vec<Wall>,
    pub(in crate::app::assembly_stage) selected: Option<u64>,
    pub(in crate::app::assembly_stage) hover: Option<u64>,
    pub(in crate::app::assembly_stage) invalid: bool,
}
impl Picker {
    pub(in crate::app::assembly_stage) fn select(&mut self, id: u64) {
        self.invalid = !self.walls.iter().any(|w| w.id == id);
        if !self.invalid {
            self.selected = Some(id);
        }
    }
}
impl State {
    pub(in crate::app::assembly_stage) fn start_pick(&mut self, m: &Model) {
        self.playing = false;
        let walls = choices(m, &self.draft);
        let selected = self
            .draft
            .support
            .filter(|id| walls.iter().any(|w| w.id == *id));
        self.picker = Some(Picker {
            walls,
            selected,
            ..Default::default()
        });
    }
    pub(in crate::app::assembly_stage) fn finish_pick(&mut self, m: &Model, apply: bool) {
        if let Some(p) = self.picker.take()
            && apply
            && let Some(w) = p.walls.iter().find(|w| Some(w.id) == p.selected)
        {
            self.draft.lid_edge(m, w.edge);
            self.options.lid_edge = w.edge;
            self.error = None;
            self.position = self.draft.limit.min(65.);
        }
    }
}
/// Isometric support diagram. Indices use the same cabinet frame as Fitting.
pub(super) fn diagram(
    p: &egui::Painter,
    r: Rect,
    chosen: u8,
    model: Option<(&Fitting, f64)>,
    accent: Color32,
    muted: Color32,
) -> [Rect; 4] {
    let v = |x: f32, y: f32| pos2(r.left() + r.width() * x, r.top() + r.height() * y);
    let corners = [v(0.39, 0.05), v(0.03, 0.33), v(0.61, 0.56), v(0.97, 0.28)];
    let down = vec2(0., r.height() * 0.40);
    let mut areas = [Rect::NOTHING; 4];
    let order = if model.is_none() {
        [0, 1, 2, 3, chosen]
    } else {
        [0, 1, 2, 3, 255]
    };
    for i in order {
        if i >= 4 {
            continue;
        }
        let a = corners[i as usize];
        let b = corners[(i as usize + 3) % 4];
        let hi = i == chosen;
        let fill = if hi {
            accent
        } else if model.is_some() {
            Color32::from_rgb(181, 134, 88)
        } else {
            muted.gamma_multiply(0.08)
        };
        let stroke = if model.is_some() {
            Color32::from_rgb(95, 62, 36)
        } else if hi {
            accent
        } else {
            muted
        };
        p.add(egui::Shape::convex_polygon(
            vec![a, b, b + down, a + down],
            fill,
            Stroke::new(1., stroke),
        ));
        areas[i as usize] = Rect::from_two_pos(a, b + down);
    }
    if model.is_none() && matches!(chosen, Fitting::TOP | Fitting::BOTTOM) {
        let offset = if chosen == Fitting::BOTTOM {
            down
        } else {
            Vec2::ZERO
        };
        p.add(egui::Shape::convex_polygon(
            corners.map(|v| v + offset).to_vec(),
            accent,
            Stroke::new(1., accent),
        ));
    }
    if let Some((f, span)) = model {
        let a = corners[chosen as usize];
        let b = corners[(chosen as usize + 3) % 4];
        let axis = (b - a).normalized();
        let orth = vec2(-axis.y, axis.x);
        for n in 0..f.count {
            let t = n as f32 / (f.count - 1) as f32;
            let margin = (f.offset / span.max(1.)).clamp(0., 0.5) as f32;
            let mid = a.lerp(b, margin + t * (1. - margin * 2.));
            let x = axis * 9.;
            let y = orth * 7.;
            let col = if f.alternate {
                Color32::LIGHT_GRAY
            } else {
                Color32::from_rgb(254, 223, 164)
            };
            p.add(egui::Shape::convex_polygon(
                vec![mid - x - y, mid + x - y, mid + x + y, mid - x + y],
                col,
                Stroke::new(1., Color32::DARK_GRAY),
            ));
            p.line_segment([mid - x, mid + x], Stroke::new(2., Color32::DARK_GRAY));
        }
    }
    areas
}
pub(super) fn wall_card(
    ui: &mut egui::Ui,
    w: &Wall,
    compact: bool,
    selected: bool,
    hot: bool,
) -> egui::Response {
    let c = Palette::for_ui(ui);
    let (r, res) = hit(ui, vec2(ui.available_width(), 58.), panel_name(w.edge));
    let p = ui.painter_at(r);
    let hover = res.hovered() || hot;
    panel(
        &p,
        r,
        if selected {
            c.accent.gamma_multiply(0.12)
        } else if hover {
            c.hovered
        } else {
            Color32::TRANSPARENT
        },
        if selected || hover {
            c.accent
        } else {
            c.border
        },
        8,
    );
    diagram(
        &p,
        Rect::from_center_size(r.left_center() + vec2(33., 0.), vec2(46., 38.)),
        w.edge,
        None,
        if compact || selected || hover {
            c.accent
        } else {
            c.ink
        },
        c.muted,
    );
    let clip = p.with_clip_rect(Rect::from_min_max(r.min, r.max - vec2(30., 0.)));
    txt(
        &clip,
        r.left_center() + vec2(65., -9.),
        Align2::LEFT_CENTER,
        panel_name(w.edge),
        12.5,
        c.ink,
    );
    txt(
        &clip,
        r.left_center() + vec2(65., 10.),
        Align2::LEFT_CENTER,
        &w.dims,
        11.5,
        c.muted,
    );
    let center = r.right_center() - vec2(19., 0.);
    if compact {
        symbol(&p, center, 14., Symbol::Arrow, c.muted);
    } else {
        p.circle(
            center,
            8.,
            if selected {
                c.accent
            } else {
                Color32::TRANSPARENT
            },
            Stroke::new(1., if selected { c.accent } else { c.border }),
        );
        if selected {
            p.add(egui::Shape::line(
                vec![
                    center + vec2(-4., 0.),
                    center + vec2(-1., 3.),
                    center + vec2(4., -3.),
                ],
                Stroke::new(1.5, c.surface),
            ));
        }
    }
    res
}
pub(super) fn support(ui: &mut egui::Ui, m: &Model, a: &mut State) {
    lid::heading_row(ui, tr!("assembly.support"));
    let mut begin = false;
    if let Some(w) = Wall::from_part(m, &a.draft) {
        begin = wall_card(ui, &w, true, false, false)
            .on_hover_text(title(m, w.id))
            .clicked();
    }
    if action(ui, tr!("assembly.pick_on_model"), false) || begin {
        a.start_pick(m);
    }
}
pub(super) fn picking(ui: &mut egui::Ui, m: &Model, a: &mut State) {
    let Some(p) = a.picker.as_mut() else { return };
    ui.text_weak(tr!("assembly.which_wall"));
    lid::heading_row(
        ui,
        &format!("{}   {}", tr!("assembly.compatible"), p.walls.len()),
    );
    let mut hover = None;
    for w in &p.walls {
        let res = wall_card(
            ui,
            w,
            false,
            Some(w.id) == p.selected,
            p.hover == Some(w.id),
        )
        .on_hover_text(title(m, w.id));
        if res.hovered() {
            hover = Some(w.id);
        }
        if res.clicked() {
            p.selected = Some(w.id);
            p.invalid = false;
        }
    }
    p.hover = hover;
    if p.invalid || p.walls.is_empty() {
        notice(ui, true, tr!("assembly.lid_none"))
    } else if let Some(w) = p.walls.iter().find(|w| Some(w.id) == p.selected) {
        ui.text_weak(format!("{} · {}", panel_name(w.edge), name(m, w.id)));
    }
    ui.separator();
    let apply = ui
        .add_enabled_ui(p.selected.is_some(), |ui| {
            action(ui, tr!("assembly.confirm_panel"), true)
        })
        .inner;
    if action(ui, tr!("common.cancel"), false) || apply {
        a.finish_pick(m, apply);
    }
}
pub(super) fn angles(ui: &mut egui::Ui, limit: &mut f64) {
    let c = Palette::for_ui(ui);
    ui.text_weak(tr!("assembly.limit"));
    let mut values = vec![45., 60., 75., 90., 110.];
    if !values.contains(limit) {
        values.push(*limit);
        values.sort_by(f64::total_cmp);
    }
    let w = (ui.available_width() + 5.) / values.len() as f32 - 5.;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        for v in values {
            let label = format!("{v}°");
            let (r, res) = hit(ui, vec2(w, 56.), &label);
            let p = ui.painter_at(r);
            let selected = *limit == v;
            let color = if selected { c.accent } else { c.muted };
            panel(
                &p,
                r,
                if selected {
                    c.accent.gamma_multiply(0.12)
                } else if res.hovered() {
                    c.hovered
                } else {
                    Color32::TRANSPARENT
                },
                if selected { color } else { c.border },
                7,
            );
            let at = r.center() - vec2(7., 0.);
            let rad = v.to_radians() as f32;
            p.line_segment([at, at + vec2(20., 0.)], Stroke::new(1., color));
            p.line_segment(
                [at, at + vec2(rad.cos(), -rad.sin()) * 18.],
                Stroke::new(3., color),
            );
            txt(
                &p,
                r.center_bottom() - vec2(0., 13.),
                Align2::CENTER_CENTER,
                label,
                12.,
                color,
            );
            if res.clicked() {
                *limit = v;
            }
        }
    });
}
