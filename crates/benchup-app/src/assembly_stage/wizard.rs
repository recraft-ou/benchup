//! Keep hardware and part choices local to the wizard until Add or Apply.
use super::*;
use catalog::{Family, Item};

pub(super) fn face_name(face: u8) -> &'static str {
    match face {
        1 => tr!("core.camera.right"),
        2 => tr!("core.camera.back"),
        3 => tr!("core.camera.left"),
        Fitting::TOP => tr!("core.camera.top"),
        Fitting::BOTTOM => tr!("core.camera.bottom"),
        _ => tr!("core.camera.front"),
    }
}

fn handle_faces(ui: &mut egui::Ui, face: &mut u8) {
    let c = Palette::for_ui(ui);
    ui.text_weak(tr!("assembly.mount_face"));
    for row in [[0, 1, Fitting::TOP], [2, 3, Fitting::BOTTOM]] {
        ui.columns(3, |cols| {
            for (ui, side) in cols.iter_mut().zip(row) {
                let label = face_name(side);
                let selected = side == *face;
                let (r, response) = hit(ui, vec2(ui.available_width(), 34.), label);
                let p = ui.painter_at(r);
                let hot = selected || response.hovered();
                panel(
                    &p,
                    r,
                    if selected {
                        c.accent.gamma_multiply(0.12)
                    } else if hot {
                        c.hovered
                    } else {
                        Color32::TRANSPARENT
                    },
                    if hot { c.accent } else { c.border },
                    7,
                );
                // Support diagrams index the wall opposite the cabinet front.
                let wall = if side < 4 { (side + 2) % 4 } else { side };
                let ink = if hot { c.accent } else { c.ink };
                panels::diagram(
                    &p,
                    Rect::from_center_size(r.left_center() + vec2(20., 0.), vec2(24., 22.)),
                    wall,
                    None,
                    ink,
                    c.muted,
                );
                txt(
                    &p,
                    r.left_center() + vec2(39., 0.),
                    Align2::LEFT_CENTER,
                    label,
                    12.5,
                    ink,
                );
                if response.clicked() {
                    *face = side;
                }
            }
        });
    }
}

#[derive(Clone)]
pub(in crate::app::assembly_stage) struct Wizard {
    f: Fitting,
    owner: Option<u64>,
    phase: usize,
    role: usize,
    selected: Option<u64>,
    filter: String,
    walls: Vec<panels::Wall>,
    parts: Vec<(u64, Bounds)>,
    error: Option<&'static str>,
    validate_parts: bool,

    preview: preview::Preview,
    hover: Option<u64>,
}
impl Wizard {
    pub(super) fn new(m: &Model, f: Fitting, owner: Option<u64>) -> Self {
        let parts = m
            .objects
            .keys()
            .copied()
            .filter(|&id| !m.is_hidden(id) && !m.is_locked(id))
            .filter_map(|id| Some((id, Fitting::default().bounds(m, id)?)))
            .collect();
        let walls = if f.lid {
            panels::choices(m, &f)
        } else {
            vec![]
        };
        let role = if f.lid && !walls.is_empty() { 1 } else { 0 };
        Self {
            f,
            owner,
            phase: 0,
            role,
            parts,
            walls,
            filter: String::new(),
            error: None,
            validate_parts: false,

            preview: Default::default(),
            hover: None,
            selected: None,
        }
    }
    pub(super) fn edit(m: &Model, fitting: &Fitting, owner: u64) -> Self {
        let mut wizard = Self::new(m, fitting.clone(), Some(owner));
        // Use the stepper's validation if a saved panel is no longer available.
        wizard.navigate(m, 2);
        wizard
    }
    pub(super) fn choose(&mut self, m: &Model, p: &Item) {
        p.apply(&mut self.f);
        self.selected = Some(p.id);
        if self.f.lid {
            self.f.lid_edge(m, self.f.front);
            self.walls = panels::choices(m, &self.f);
            if self.f.support.is_none()
                && let Some(w) = self.walls.first()
            {
                self.f.lid_edge(m, w.edge);
            }
        }
        self.error = None;
    }
    fn roles(&self) -> Vec<&'static str> {
        match self.f.kind {
            Hinge => vec![
                if self.f.lid {
                    tr!("assembly.lid")
                } else {
                    tr!("assembly.door")
                },
                tr!("assembly.support"),
            ],
            Slide | Pins => vec![
                if self.f.kind == Slide {
                    tr!("assembly.drawer")
                } else {
                    tr!("assembly.shelf")
                },
                tr!("assembly.lpanel"),
                tr!("assembly.rpanel"),
            ],
            Pull => vec![tr!("assembly.part")],
        }
    }
    fn assignment(&self, role: usize) -> Option<u64> {
        match role {
            0 => (self.f.part != 0).then_some(self.f.part),
            1 => self.f.support,
            _ => self.f.opposite,
        }
    }
    fn missing(&self, role: usize) -> bool {
        self.assignment(role).is_none_or(|id| {
            if self.f.lid && role == 1 {
                !self.walls.iter().any(|wall| wall.id == id)
            } else {
                !self.parts.iter().any(|&(part, _)| part == id)
            }
        })
    }

    fn check_parts(&mut self) -> bool {
        let first = (0..self.roles().len()).find(|&role| self.missing(role));
        self.validate_parts = first.is_some();
        if let Some(role) = first {
            if self.role != role {
                self.role = role;
                self.filter.clear();
            }
        }
        first.is_none()
    }

    fn remember(&self, options: &mut Options) {
        let f = &self.f;
        if let Some(id) = self.selected {
            *options.catalog.preference(Family::of(f)) = Some(id);
        }
        if f.lid {
            options.lid_edge = f.front;
            options.lid_steel = f.alternate;
            options.lid_count = f.count;
            options.lid_gap = f.offset;
            options.lid_drill = f.drill;
            options.lid_limit = f.limit;
        } else {
            options.kind = f.kind;
            if f.kind != Pull {
                options.front = f.front;
            }
            options.right = f.right;
            options.alternate[f.kind as usize] = f.alternate;
        }
    }

    fn navigate(&mut self, m: &Model, step: usize) {
        // Opening the wizard always supplies a model, including the saved
        // specification of a fitting that has since left the catalog.
        self.error = None;
        self.hover = None;
        self.preview.hovered = None;
        self.preview.reveal = None;
        self.phase = if step == 2 && !self.check_parts() {
            1
        } else {
            step
        };
        if self.phase == 2
            && self.f.kind == Pull
            && let Some(b) = self.f.bounds(m, self.f.part)
        {
            handle::fit_to_face(&mut self.f, b);
        }
    }

    fn stepper(&self, ui: &mut egui::Ui) -> Option<usize> {
        let c = Palette::for_ui(ui);
        let labels = [
            tr!("app.model"),
            tr!("cutting_view.parts"),
            tr!("assembly.install"),
        ];
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
        let width = row.width() / labels.len() as f32;
        let mut target = None;
        let mut line_start = None;
        for (i, label) in labels.into_iter().enumerate() {
            let cell = Rect::from_min_size(
                row.left_top() + vec2(width * i as f32, 0.),
                vec2(width, row.height()),
            );
            let active = self.phase == i;
            let response = ui.interact(
                cell,
                ui.scope_id().with(("assembly_step", i)),
                Sense::click(),
            );
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, label)
            });
            let hot = !active && (response.hovered() || response.has_focus());
            let ink = if active || hot { c.ink } else { c.muted };
            let galley = ui
                .painter()
                .layout_no_wrap(label.into(), FontId::proportional(13.), ink);
            let full = galley.size().x + 31.;
            let compact = full > width - 6.;
            let span = if compact { 22. } else { full };
            let at = cell.center() - vec2(span * 0.5 - 11., 0.);
            let group = Rect::from_center_size(cell.center(), vec2(span + 16., 32.));
            if let Some(from) = line_start
                && from < group.left() - 6.
            {
                ui.painter()
                    .hline(from..=group.left() - 6., at.y, Stroke::new(1., c.border));
            }
            line_start = Some(group.right() + 6.);
            if hot {
                ui.painter().rect_filled(group, 7, c.hovered);
            }
            let color = if active { c.accent } else { c.border };
            ui.painter().circle(
                at,
                11.,
                if active { color } else { Color32::TRANSPARENT },
                Stroke::new(1., color),
            );
            txt(
                ui.painter(),
                at,
                Align2::CENTER_CENTER,
                if self.phase > i {
                    "✓".into()
                } else {
                    (i + 1).to_string()
                },
                11.5,
                if active { c.surface } else { ink },
            );
            if !compact {
                ui.painter()
                    .galley(at + vec2(20., -galley.size().y * 0.5), galley, ink);
            }
            if !active && response.clicked() {
                target = Some(i);
            }
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            if compact {
                response.on_hover_text(label);
            }
        }
        target
    }

    fn choose_part(&mut self, m: &Model, id: u64) {
        match self.role {
            0 => {
                self.f.part = id;
                if self.f.support == Some(id) {
                    self.f.support = None
                }
                if self.f.opposite == Some(id) {
                    self.f.opposite = None
                }
                if self.f.lid {
                    self.f.lid_edge(m, self.f.front);
                    self.walls = panels::choices(m, &self.f);
                    if self.f.support.is_none()
                        && let Some(w) = self.walls.first()
                    {
                        self.f.lid_edge(m, w.edge);
                    }
                }
            }
            1 => self.f.support = Some(id),
            _ => self.f.opposite = Some(id),
        }
        self.role = (self.role + 1).min(self.roles().len() - 1);
        self.filter.clear();
        self.error = None;
    }
    fn part_tabs(&mut self, ui: &mut egui::Ui, roles: &[&str]) {
        let c = Palette::for_ui(ui);
        let width = ui.available_width() / roles.len() as f32;
        let labels: Vec<_> = roles
            .iter()
            .map(|role| {
                ui.painter().layout(
                    (*role).into(),
                    FontId::proportional(13.),
                    c.ink,
                    (width - 38.).max(1.),
                )
            })
            .collect();
        let height = labels
            .iter()
            .map(|label| label.size().y + 16.)
            .fold(38., f32::max);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        ui.painter()
            .hline(row.x_range(), row.bottom(), Stroke::new(1., c.border));
        for (index, label) in labels.iter().enumerate() {
            let rect = Rect::from_min_size(
                row.left_top() + vec2(index as f32 * width, 0.),
                vec2(width, height),
            );
            let active = index == self.role;
            let assigned = !self.missing(index);
            let warning = !assigned && self.validate_parts;
            let response = ui
                .interact(
                    rect,
                    ui.scope_id().with(("assembly_part_role", index)),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::Tab, ui.is_enabled(), active, roles[index])
            });
            let hot = response.hovered() || response.has_focus();
            let p = ui.painter_at(rect);
            if hot || active {
                p.rect_filled(rect.shrink2(vec2(2., 3.)), 6, c.hovered);
            }
            if active {
                p.hline(
                    rect.x_range(),
                    rect.bottom() - 1.,
                    Stroke::new(2., c.accent),
                );
            }
            let offset = if assigned || warning { 12. } else { 0. };
            let center = rect.center() - vec2(offset, 1.);
            let ink = if active || hot { c.ink } else { c.muted };
            p.galley_with_override_text_color(center - label.size() * 0.5, label.clone(), ink);
            let status = center + vec2(label.size().x * 0.5 + 15., 0.);
            if assigned {
                badge(&p, status, false);
            } else if warning {
                icons::sized_line_icon(&p, status, "warning", ui.visuals().warn_fg_color, 20.);
            }
            if response.clicked() && !active {
                self.role = index;
                self.filter.clear();
                self.preview.hovered = None;
                self.preview.reveal = None;
            }
            if warning {
                response.on_hover_text(tr!("assembly.complete_parts"));
            }
        }
        ui.add_space(5.);
    }
    fn parts_ui(&mut self, ui: &mut egui::Ui, m: &Model, stock: &stock_settings::Settings) {
        self.hover = None;
        let roles = self.roles();
        if roles.len() > 1 {
            self.part_tabs(ui, &roles);
        }
        if self.f.lid && self.role == 1 {
            ui.text_strong(tr!("assembly.which_wall"));
            if self.walls.is_empty() {
                notice(ui, true, tr!("assembly.lid_none"));
            }
            let c = Palette::for_ui(ui);
            for pair in self.walls.chunks(2) {
                ui.columns(2, |cols| {
                    for (ui, w) in cols.iter_mut().zip(pair) {
                        let (r, res) = hit(
                            ui,
                            vec2(ui.available_width(), 80.),
                            panels::panel_name(w.edge),
                        );
                        let on = Some(w.id) == self.f.support;
                        let hot = res.hovered() || self.preview.hovered == Some(w.id);
                        let p = ui.painter_at(r);
                        part_card(&p, r, &c, on, hot);
                        panels::diagram(
                            &p,
                            Rect::from_center_size(r.center() - vec2(0., 10.), vec2(53., 42.)),
                            w.edge,
                            None,
                            if hot {
                                c.accent
                            } else {
                                part_color(stock, m, w.id)
                            },
                            c.muted,
                        );
                        txt(
                            &p,
                            r.center_bottom() - vec2(0., 15.),
                            Align2::CENTER_CENTER,
                            lid::edge_name(w.edge),
                            12.,
                            if hot { c.accent } else { c.ink },
                        );
                        if res.hovered() {
                            self.hover = Some(w.id);
                        }
                        if res.on_hover_text(title(m, w.id)).clicked() {
                            self.f.lid_edge(m, w.edge);
                        }
                    }
                });
            }
            ui.text_weak(tr!("assembly.pick_description"));
            return;
        }
        let _ = catalog::search(ui, &mut self.filter, false);
        let filter = self.filter.trim().to_lowercase();
        let mut pick = None;
        let mut found = false;
        let selected = self.assignment(self.role);
        let reveal = self.preview.reveal.take();
        let mut preview = None;
        egui::ScrollArea::vertical()
            .id_salt(("hardware_parts", self.role))
            .max_height(238.)
            .show(ui, |ui| {
                for &(id, b) in &self.parts {
                    if !eligible_part(m, &self.f, self.role, selected, &filter, id) {
                        continue;
                    }
                    let d = (b.hi - b.lo) * 1000.;
                    let text = format!("{:.0} × {:.0} × {:.0} mm", d.x, d.y, d.z);
                    let c = Palette::for_ui(ui);
                    let (r, res) = hit(ui, vec2(ui.available_width(), 50.), name(m, id));
                    found = true;
                    if reveal == Some(id) && !ui.clip_rect().contains_rect(r) {
                        ui.scroll_to_rect_animation(r, None, egui::style::ScrollAnimation::none());
                    }
                    if ui.is_rect_visible(r) {
                        let p = ui.painter_at(r);
                        let on = selected == Some(id);
                        let hot = res.hovered() || self.preview.hovered == Some(id);
                        part_card(&p, r, &c, on, hot);
                        block(
                            &p,
                            Rect::from_center_size(r.left_center() + vec2(29., 0.), vec2(41., 36.)),
                            b,
                            b,
                            if hot {
                                c.accent
                            } else {
                                part_color(stock, m, id)
                            },
                        );
                        txt(
                            &p,
                            r.left_center() + vec2(56., -9.),
                            Align2::LEFT_CENTER,
                            name(m, id),
                            13.,
                            c.ink,
                        );
                        txt(
                            &p,
                            r.left_center() + vec2(56., 10.),
                            Align2::LEFT_CENTER,
                            text,
                            11.,
                            c.muted,
                        );
                        if res.hovered() {
                            preview = Some(id);
                        }
                        if res.on_hover_text(title(m, id)).clicked() {
                            pick = Some(id);
                        }
                    }
                }
            });
        if !found {
            ui.text_weak(tr!("assembly.no_parts"));
        }
        if let Some(id) = pick {
            self.choose_part(m, id);
        }
        self.hover = preview;
    }

    fn illustration(
        &mut self,
        ui: &mut egui::Ui,
        m: &Model,
        finished: &Model,
        catalog: Option<&surface_appearance::Catalog>,
        options: &mut Options,
        settings: &settings::GeneralSettings,
    ) {
        let curr = &settings.stock.currency;
        if self.phase == 0 {
            self.preview
                .product(ui, m, &self.f, curr, &mut options.product_view, settings);
            return;
        }
        let parts = self.phase == 1;
        let wall = parts && self.f.lid && self.role == 1;
        let current = self.assignment(self.role);
        let filter = self.filter.trim().to_lowercase();
        let highlight = if parts {
            self.hover.or(current)
        } else {
            Some(self.f.part)
        };
        let caption = if parts {
            self.roles()[self.role].to_string()
        } else if self.f.lid {
            format!(
                "{} · {}",
                tr!("assembly.lid_edge"),
                lid::edge_name(self.f.front)
            )
        } else {
            format!(
                "{} · {}",
                if self.f.kind == Pull {
                    tr!("assembly.mount_face")
                } else {
                    tr!("assembly.facing")
                },
                face_name(self.f.front)
            )
        };
        let Some(id) = self.preview.placement(
            ui,
            m,
            finished,
            catalog,
            self.owner,
            &self.f,
            &mut options.placement_view,
            settings,
            parts,
            wall.then_some(self.f.part),
            highlight,
            |id| {
                if wall {
                    self.walls.iter().any(|w| w.id == id)
                } else {
                    self.parts.iter().any(|&(part, _)| part == id)
                        && eligible_part(m, &self.f, self.role, current, &filter, id)
                }
            },
            &caption,
            curr,
        ) else {
            return;
        };
        if wall {
            if let Some(w) = self.walls.iter().find(|w| w.id == id) {
                self.f.lid_edge(m, w.edge);
            }
        } else {
            self.choose_part(m, id);
        }
        ui.ctx().request_repaint();
    }
    fn placement(&mut self, ui: &mut egui::Ui, m: &Model, curr: &str) {
        ui.spacing_mut().item_spacing.x = 6.;
        let f = &mut self.f;
        let (title, sub) = product(f);
        ui.text_strong(title);
        ui.text_weak(sub);
        ui.separator();
        if f.lid {
            panels::angles(ui, &mut f.limit);
            if let Some(b) = f.bounds(m, f.part) {
                let max = f.max_lid_count(b);
                inspector_field(ui, "lid_count", tr!("estimate_pdf.quantity"), |ui| {
                    ui.spacing_mut().slider_width = (ui.available_width() - 54.).max(24.);
                    ui.control_slider(egui::Slider::new(&mut f.count, 2..=max).integer())
                });
                let range = f.min_lid_offset()..=f.max_lid_offset(b);
                f.offset = f.offset.clamp(*range.start(), *range.end());
                inspector_field(ui, "lid_offset", tr!("assembly.lid_end"), |ui| {
                    ui.spacing_mut().slider_width = (ui.available_width() - 80.).max(24.);
                    ui.control_slider(
                        egui::Slider::new(&mut f.offset, range)
                            .suffix(" mm")
                            .max_decimals(0)
                            .step_by(1.),
                    )
                });
            }
        } else {
            if f.kind == Pull {
                let previous = f.front;
                handle_faces(ui, &mut f.front);
                if previous != f.front
                    && let Some(b) = f.bounds(m, f.part)
                {
                    handle::fit_to_face(f, b);
                }
                handle::controls(ui, m, f);
            } else {
                ui.text_weak(tr!("assembly.facing"));
                ui.horizontal_wrapped(|ui| {
                    for (i, dir) in ["↓", "→", "↑", "←"].into_iter().enumerate() {
                        let text = face_name(i as u8);
                        ui.selectable_value(&mut f.front, i as u8, format!("{dir} {text}"));
                    }
                });
                if f.kind == Hinge {
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(&mut f.right, false, tr!("assembly.leftedge"));
                        ui.selectable_value(&mut f.right, true, tr!("assembly.rightedge"));
                    });
                    hinge_placement(ui, f);
                } else {
                    number(ui, tr!("app.offset"), &mut f.offset, 4., 2000., " mm");
                }
                if f.kind == Slide {
                    number(ui, tr!("app.height"), &mut f.rise, -3000., 3000., " mm");
                }
            }
            if f.max_travel() > 0. {
                let max = f.max_travel();
                let suffix = unit(f);
                number(ui, tr!("assembly.limit"), &mut f.limit, 1., max, suffix);
            }
        }
        ui.checkbox(&mut f.drill, tr!("assembly.drill"));
        ui.separator();
        if f.lid {
            ui.text_weak(format!(
                "{} · {}",
                tr!("assembly.support"),
                panels::panel_name(f.front)
            ));
        }
        number(
            ui,
            &tr!("estimate_pdf.unit_price", currency::code(curr)),
            &mut f.unit_price,
            0.,
            1e7,
            "",
        );
        lid::stat(ui, tr!("assembly.lid_estimate"), cost(curr, f.cost()));
    }
}
// List and viewport use the same candidates, including the active search.
fn eligible_part(
    m: &Model,
    f: &Fitting,
    role: usize,
    current: Option<u64>,
    filter: &str,
    id: u64,
) -> bool {
    (role == 0 || m.is_board_object(id))
        && (role != 0 || !f.lid || State::horizontal(m, id))
        && (current == Some(id) || !f.parts().any(|part| part == id))
        && (filter.is_empty() || title(m, id).to_lowercase().contains(filter))
}

fn part_card(p: &egui::Painter, r: Rect, c: &Palette, selected: bool, hovered: bool) {
    let (fill, stroke) = if hovered {
        (c.accent.gamma_multiply(0.12), c.accent)
    } else if selected {
        (c.hovered, c.muted)
    } else {
        (Color32::TRANSPARENT, c.border)
    };
    panel(p, r, fill, stroke, 8);
}

fn part_color(stock: &stock_settings::Settings, m: &Model, id: u64) -> Color32 {
    let object = &m.objects[&id];
    if let Some(material) = m.object_stock_material(object) {
        return stock.wood_color(object.stock_material_id, material);
    }
    let [r, g, b] = stock_settings::WoodType::default().appearance().0;
    Color32::from_rgb(r, g, b)
}

// Static thumbnails in the part list. The main preview uses the evaluated model.
fn block(p: &egui::Painter, r: Rect, b: Bounds, all: Bounds, color: Color32) {
    let d = all.hi - all.lo;
    let scale = (r.width() / (d.x + d.y * 0.58).max(0.001) as f32)
        .min(r.height() / (d.z + 0.25 * d.x + 0.36 * d.y).max(0.001) as f32);
    let xy = |pt: DVec3| {
        let v = (pt - all.center()).as_vec3();
        r.center() + vec2(v.x + v.y * 0.58, v.x * 0.25 - v.y * 0.36 - v.z) * scale
    };
    let corners = b.corners().map(xy);
    for (face, k) in [
        ([1, 3, 7, 5], 0.68),
        ([0, 1, 5, 4], 0.88),
        ([4, 5, 7, 6], 1.),
    ] {
        p.add(egui::Shape::convex_polygon(
            face.map(|i| corners[i]).to_vec(),
            color.gamma_multiply(k),
            Stroke::new(0.8, color),
        ));
    }
}

impl BenchUpApp {
    pub(super) fn hardware_library(&mut self, ui: &mut egui::Ui, r: Rect) {
        let a = &mut self.assembly;
        let mut start = None;
        let mut manage = false;
        let open = Self::add_library_menu(
            ui,
            r,
            "add_hardware",
            tr!("assembly.add_fitting"),
            a.options.library_open,
            |ui, height, focus| {
                ui.text_heading(tr!("assembly.add_fitting"));
                ui.add_space(6.);
                let search = catalog::search(ui, &mut a.options.library_query, focus);
                let mut matching = a
                    .options
                    .catalog
                    .items
                    .iter()
                    .filter(|p| p.matches(&a.options.library_query));
                if let Some(single) = matching.next()
                    && matching.next().is_none()
                    && search.has_focus()
                    && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
                {
                    start = Some(single.clone());
                }
                ui.add_space(5.);
                let mut results = egui::ScrollArea::vertical().max_height(height);
                if search.changed() {
                    results = results.vertical_scroll_offset(0.);
                }
                results.show(ui, |ui| {
                    let mut found = false;
                    for family in catalog::FAMILIES {
                        let entries: Vec<_> = a
                            .options
                            .catalog
                            .items
                            .iter()
                            .filter(|p| p.family == family && p.matches(&a.options.library_query))
                            .collect();
                        let Some(item) = entries
                            .iter()
                            .find(|p| Some(p.id) == a.options.catalog.preferred_id(family))
                            .or(entries.first())
                            .copied()
                        else {
                            continue;
                        };
                        found = true;
                        let sub = if entries.len() > 1 {
                            tr!("assembly.models", entries.len())
                        } else {
                            item.name().to_owned()
                        };
                        if row(ui, family.symbol(item.alt), family.task(), &sub) {
                            start = Some(item.clone());
                        }
                    }
                    if !found {
                        ui.text_weak(tr!("assembly.no_models"));
                    }
                });
                ui.separator();
                manage = action(ui, tr!("assembly.manage"), false);
            },
        );
        a.options.library_open = open && !manage && start.is_none();
        if manage {
            self.settings_open = true;
            self.general_settings.section = settings::Section::Hardware;
        }
        if let Some(item) = start {
            self.start_assembly(&item);
        }
    }

    // The illustrated chooser and the searchable + menu share one entry path.
    pub(super) fn start_assembly(&mut self, item: &Item) {
        let m = &self.doc.model;
        let a = &mut self.assembly;
        let selected = self
            .selected
            .iter()
            .copied()
            .find(|&id| m.objects.contains_key(&id));
        let f = if item.family == Family::Lid {
            let part = selected
                .filter(|&id| State::horizontal(m, id))
                .or_else(|| State::suggest_lid(m, &a.options))
                .or_else(|| {
                    m.objects
                        .keys()
                        .copied()
                        .find(|&id| State::horizontal(m, id))
                })
                .unwrap_or_default();
            State::lid_draft(&a.options, part)
        } else {
            a.options
                .fitting(selected.unwrap_or(a.draft.part), item.family.kind())
        };
        let mut w = Wizard::new(m, f, None);
        w.choose(m, item);
        if w.f.lid && !w.walls.is_empty() {
            w.role = 1;
        }
        if w.f.kind == Pull {
            if State::horizontal(m, w.f.part) && a.options.handle_face.is_none() {
                w.f.front = Fitting::TOP;
            }
            handle::initial_placement(m, &mut w.f);
        }
        a.playing = false;
        a.dialog = Some(Dialog::Edit(w));
    }
    pub(super) fn fitting_wizard(&mut self, ctx: &egui::Context, mut w: Wizard) {
        let m = &self.doc.model;
        let a = &mut self.assembly;
        let settings = &self.general_settings;
        let curr = &settings.stock.currency;
        let finished = self
            .joinery_geometry
            .result
            .as_ref()
            .filter(|_| m.has_machining())
            .map_or(m, |result| &result.model);
        let family = Family::of(&w.f);
        a.playing = false;
        let (mut cancel, mut advance, mut manage) = (false, false, false);
        let mut target = None;
        let response = Modal::new("assembly_fit", 796.).show(ctx, |modal| {
            modal.header(|ui| {
                ui.text_heading(if w.owner.is_some() {
                    tr!("assembly.lid_edit")
                } else {
                    family.task()
                });
            });
            modal.body(|ui| {
                target = w.stepper(ui);
                ui.separator();
                ui.add_space(6.);
                let before = w.f.clone();
                let mut columns = |ui: &mut egui::Ui, left: bool| {
                    if left {
                        w.illustration(
                            ui,
                            m,
                            finished,
                            a.surfaces.as_deref(),
                            &mut a.options,
                            settings,
                        );
                        if w.phase == 2 && w.f.kind == Pull {
                            handle::diagram(ui, m, &mut w.f);
                        }
                    } else if w.phase == 0 {
                        ui.text_strong(tr!("assembly.which_model"));
                        egui::ScrollArea::vertical()
                            .max_height(245.)
                            .show(ui, |ui| {
                                let mut found = false;
                                for p in a
                                    .options
                                    .catalog
                                    .items
                                    .iter()
                                    .filter(|p| p.family == family)
                                {
                                    let selected = !found
                                        && w.selected.map_or_else(
                                            || {
                                                let mut sample = w.f.clone();
                                                p.apply(&mut sample);
                                                w.f.spec.as_ref().map_or(
                                                    p.alt == w.f.alternate,
                                                    |_| {
                                                        w.f.spec == sample.spec
                                                            && w.f.unit_price == p.price
                                                    },
                                                )
                                            },
                                            |id| p.id == id,
                                        );
                                    found |= selected;
                                    if catalog::artwork(
                                        ui,
                                        family,
                                        p.alt,
                                        p.name(),
                                        &p.detail(),
                                        &cost(curr, p.price),
                                        selected,
                                    ) {
                                        w.choose(m, p);
                                    }
                                }
                                if !found {
                                    let (name, detail) = product(&w.f);
                                    catalog::artwork(
                                        ui,
                                        family,
                                        w.f.alternate,
                                        name,
                                        &detail,
                                        &cost(curr, w.f.unit_price),
                                        true,
                                    );
                                }
                            });
                        ui.text_weak(if family == Family::Slides {
                            tr!("assembly.price_pair")
                        } else {
                            tr!("assembly.price_one")
                        });
                        ui.separator();
                        ui.visuals_mut().hyperlink_color = Palette::for_ui(ui).accent;
                        manage = ui.link(tr!("assembly.manage")).clicked();
                    } else if w.phase == 1 {
                        w.parts_ui(ui, m, &settings.stock)
                    } else {
                        w.placement(ui, m, curr);
                    }
                };
                ui.spacing_mut().item_spacing.x = 20.;
                if ui.available_width() < 560. {
                    columns(ui, true);
                    columns(ui, false)
                } else {
                    ui.columns(2, |cols| {
                        // Apply controls before issuing this frame's GPU draw.
                        columns(&mut cols[1], false);
                        columns(&mut cols[0], true);
                    });
                }
                if before != w.f {
                    w.error = None;
                    ui.ctx().request_repaint();
                }
                if let Some(msg) = w.error {
                    notice(ui, true, msg);
                }
            });
            modal.footer(|ui| {
                cancel = ui.button(tr!("common.cancel")).clicked();
                let text = if w.phase < 2 {
                    tr!("assembly.continue")
                } else if w.owner.is_some() {
                    tr!("common.apply")
                } else {
                    tr!("assembly.add_assembly")
                };
                advance = primary_button(ui, text, true).clicked();
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if w.phase > 0 && ui.button(tr!("assembly.previous")).clicked() {
                        target = Some(w.phase - 1);
                    }
                });
            });
        });
        // The shared modal shell routes Escape to the top layer. Keep the
        // parent header and its dimensions intact while Settings is open.
        if self.settings_open {
            self.assembly.dialog = Some(Dialog::Edit(w));
            return;
        }
        if cancel || response.should_close() {
            return;
        }
        if manage {
            self.settings_open = true;
            self.general_settings.section = settings::Section::Hardware;
        }
        if let Some(step) = target.or_else(|| (advance && w.phase < 2).then_some(w.phase + 1)) {
            w.navigate(m, step);
            ctx.request_repaint();
        } else if advance && w.phase == 2 {
            w.error = None;
            if !w.check_parts() {
                w.phase = 1;
            } else if let Err(error) = w.f.layout(m) {
                w.error = Some(error);
            } else if w.f.lid
                && Scene::new(m, finished, w.owner, &w.f, a.surfaces.as_deref(), true)
                    .stop
                    .is_some_and(|(angle, _)| angle < w.f.limit)
            {
                w.error = Some(tr!("assembly.contact"));
            } else {
                let previous_error = a.error.take();
                if self.commit_fitting(ctx, w.owner, &w.f, false) {
                    w.remember(&mut self.assembly.options);
                    ctx.request_repaint();
                    return;
                }
                // A failed drill operation or permission check leaves this dialog
                // open and the previously selected project's inspector intact.
                w.error = Some(
                    self.assembly
                        .error
                        .take()
                        .unwrap_or(tr!("assembly.invalid")),
                );
                self.assembly.error = previous_error;
            }
        }
        self.assembly.dialog = Some(Dialog::Edit(w));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_only_unassigned_roles_and_focus_the_first_one() {
        let m = crate::project_files::decode(include_bytes!("../../../../assets/start/box.bup"))
            .unwrap()
            .model;
        for (kind, count) in [(Hinge, 2), (Slide, 3), (Pins, 3), (Pull, 1)] {
            let mut w = Wizard::new(&m, Options::default().fitting(0, kind), None);
            assert!(!w.validate_parts);
            assert_eq!(w.roles().len(), count);
            for index in 0..count {
                w.role = count - 1;
                assert!(!w.check_parts());
                assert!(w.validate_parts);
                assert_eq!(w.role, index);
                for i in 0..count {
                    assert_eq!(w.missing(i), i >= index);
                }
                let id = w.parts[index].0;
                w.choose_part(&m, id);
                assert!(!w.missing(index));
            }
            assert!(w.check_parts());
            assert!(!w.validate_parts);
        }
    }

    #[test]
    fn candidate_list_and_orbit_pick_respect_occupied_parts_and_search() {
        let m = crate::project_files::decode(include_bytes!("../../../../assets/start/box.bup"))
            .unwrap()
            .model;
        let f = Options::default().fitting(346, Hinge);
        assert!(eligible_part(&m, &f, 0, Some(346), "lid", 346));
        assert!(!eligible_part(&m, &f, 0, Some(346), "side", 346));
        assert!(!eligible_part(&m, &f, 1, None, "", 346));
        assert!(eligible_part(&m, &f, 1, None, "side", 79));
    }
}
