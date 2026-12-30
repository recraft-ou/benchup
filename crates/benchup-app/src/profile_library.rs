//! Personal router bits live in inspector preferences. A project receives a
//! snapshot only when a validated group of edge cuts is committed.
use super::*;
use benchup_core::{
    LengthUnit,
    router::{Bit, Node, Pattern},
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
#[path = "profile_art.rs"]
mod art;
#[path = "profile_detail.rs"]
mod detail;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Choice {
    Set(usize),
    Personal(usize),
    Standard(Profile),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::app) struct Library {
    pub(in crate::app) saved: Vec<Settings>,
    sets: [Settings; 2],
    current: Choice,
    filter: usize,
    view: usize,
    gap: f32,
    angles: Option<[f64; 2]>,
    tool: usize,
    snap: bool,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            saved: vec![],
            sets: [
                Settings::matched_bit(Pattern::Shaker),
                Settings::matched_bit(Pattern::Ogee),
            ],
            current: Choice::Set(0),
            filter: 0,
            view: 0,
            gap: 0.8,
            angles: None,
            tool: 0,
            snap: true,
        }
    }
}

impl Library {
    pub(super) fn sanitize(&mut self) {
        self.saved.retain(|s| s.bit.is_some() && s.valid());
        for (set, original) in self.sets.iter_mut().zip(Self::default().sets) {
            if !set.valid()
                || set.bit.as_ref().map(|b| &b.pattern) != original.bit.as_ref().map(|b| &b.pattern)
            {
                *set = original;
            }
        }
        if !match self.current {
            Choice::Set(i) => i < 2,
            Choice::Personal(i) => i < self.saved.len(),
            Choice::Standard(p) => SHAPING_PROFILES.contains(&p),
        } {
            self.current = Choice::Set(0);
        }
        self.filter = self.filter.min(2);
        self.view = self.view.min(2);
        self.tool = self.tool.min(2);
        self.angles = self
            .angles
            .filter(|[yaw, pitch]| yaw.is_finite() && pitch.is_finite());
        self.gap = self.gap.clamp(0., 1.);
    }

    pub(in crate::app) fn matching(&self, s: &Settings) -> Option<usize> {
        let bit = s.bit.as_ref()?;
        self.saved.iter().position(|item| {
            item.bit.as_ref().is_some_and(|b| {
                b.name == bit.name
                    && b.pattern == bit.pattern
                    && b.stock == bit.stock
                    && b.clearance == bit.clearance
                    && item.width == s.width
                    && item.depth == s.depth
                    && item.offset == s.offset
            })
        })
    }

    fn save(&mut self, index: Option<usize>, settings: Settings) {
        let i = if let Some(i) = index {
            self.saved[i] = settings;
            i
        } else {
            self.saved.insert(0, settings);
            0
        };
        self.current = Choice::Personal(i);
        self.filter = 2;
    }
}

#[derive(Default)]
pub(in crate::app) struct Dialog {
    search: String,
    edit: Option<Sketch>,
    delete: bool,
    error: Option<String>,
    working: Settings,
    detail: detail::Detail,
}

struct Sketch {
    original: Settings,
    draft: Settings,
    index: Option<usize>,
    point: usize,
    dragging: bool,
}

fn bit_mut(settings: &mut Settings) -> &mut Bit {
    Arc::make_mut(settings.bit.as_mut().expect("library profile"))
}

fn stock(settings: &Settings) -> f64 {
    settings.bit.as_ref().map_or(0.01905, |b| b.stock)
}

fn paired(s: &Settings) -> bool {
    s.bit.as_ref().is_some_and(|b| b.paired())
}
fn cope(s: &Settings) -> bool {
    s.bit.as_ref().is_some_and(|b| b.cope)
}
pub(in crate::app) fn name(s: &Settings) -> &str {
    s.bit
        .as_ref()
        .map_or_else(|| s.profile.label(), |b| b.title())
}

fn contour(s: &Settings, right: bool) -> Result<Vec<DVec2>, &'static str> {
    if s.bit.is_some() {
        if cope(s) == right {
            return s.bit_contour(stock(s));
        }
        let mut pass = s.clone();
        bit_mut(&mut pass).cope = right;
        return pass.bit_contour(stock(s));
    }
    let mut path = s.square_corner_boundary()?;
    if s.profile == Profile::Groove {
        path.splice(0..0, [DVec2::ZERO, DVec2::new(s.offset, 0.)]);
    }
    if path.last().is_none_or(|p| p.x >= stock(s)) {
        return Err(tr!("router.profile_does_not_fit"));
    }
    path.push(DVec2::new(stock(s), 0.));
    Ok(path.into_iter().map(|p| DVec2::new(p.y, p.x)).collect())
}

impl Sketch {
    fn new(source: Option<&Settings>, index: Option<usize>) -> Self {
        let mut draft = source
            .cloned()
            .unwrap_or_else(|| Settings::matched_bit(Pattern::Shaker));
        let title = match source {
            None => tr!("bits.custom").to_owned(),
            Some(s) if index.is_some() => name(s).to_owned(),
            Some(s) => format!("{} · {}", name(s), tr!("context_menu.copy")),
        };
        if draft.bit.is_none() || source.is_none() {
            let nodes = if source.is_some() {
                contour(&draft, false)
                    .unwrap()
                    .into_iter()
                    .map(|p| Node::new(p.x, p.y))
                    .collect()
            } else {
                vec![
                    Node::new(0.008, 0.),
                    Node {
                        depth: 0.003,
                        height: 0.005,
                        bend: -0.0012,
                    },
                    Node::new(0.003, 0.008),
                    Node::new(0., 0.008),
                    Node::new(0., 0.01905),
                ]
            };
            draft.profile = Profile::Library;
            draft.bit = Some(Arc::new(Bit {
                name: String::new(),
                pattern: Pattern::Drawn(nodes),
                stock: 0.01905,
                clearance: 0.,
                cope: false,
            }));
        }
        bit_mut(&mut draft).name = title.chars().take(55).collect();
        Self {
            original: draft.clone(),
            draft,
            index,
            point: 1,
            dragging: false,
        }
    }
}

fn choose(ui: &mut egui::Ui, selected: &mut usize, labels: &[&str]) {
    workshop_controls::group(ui, |ui| {
        for (i, label) in labels.iter().enumerate() {
            if ui
                .add(egui::Button::selectable(*selected == i, *label))
                .clicked()
            {
                *selected = i;
            }
        }
    });
}

pub(super) fn pass(ui: &mut egui::Ui, s: &mut Settings) {
    if !paired(s) {
        return;
    }
    let mut side = usize::from(cope(s));
    choose(ui, &mut side, &[tr!("bits.stick"), tr!("bits.cope")]);
    if cope(s) != (side == 1) {
        bit_mut(s).cope = side == 1;
    }
    ui.text_weak(if side == 0 {
        tr!("bits.stick_hint")
    } else {
        tr!("bits.cope_hint")
    });
}

fn field(ui: &mut egui::Ui, key: &str, label: &str, value: &mut f64, unit: UnitSettings) {
    let range = if key == "bend" {
        -100. ..=100.
    } else {
        0. ..=100.
    };
    crate::inspector_table::inspector_field(ui, key, label, |ui| {
        ui.add(precision::length_drag(value, unit).range(range))
    });
}

fn dimensions(ui: &mut egui::Ui, s: &mut Settings, unit: UnitSettings) {
    ui.text_strong(tr!("bits.shared"));
    field(ui, "stock", tr!("bits.stock"), &mut bit_mut(s).stock, unit);
    field(ui, "width", tr!("bits.width"), &mut s.width, unit);
    field(ui, "depth", tr!("bits.depth"), &mut s.depth, unit);
    field(ui, "offset", tr!("bits.offset"), &mut s.offset, unit);
    field(
        ui,
        "clearance",
        tr!("bits.clearance"),
        &mut bit_mut(s).clearance,
        unit,
    );
}

fn length(value: f64, unit: UnitSettings) -> String {
    unit.format_workshop_length(value)
}

fn status(ui: &mut egui::Ui, s: &Settings, unit: UnitSettings) -> bool {
    let result = contour(s, false);
    let err = result
        .err()
        .or_else(|| (!s.valid()).then_some(tr!("router.invalid_settings")));
    let colors = Palette::for_ui(ui);
    let color = if err.is_some() {
        ui.visuals().error_fg_color
    } else {
        colors.green
    };
    egui::Frame::new()
        .fill(color.gamma_multiply(0.09))
        .inner_margin(9)
        .corner_radius(8)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let message = if let Some(e) = err {
                e.to_owned()
            } else if paired(s) {
                format!(
                    "✓  {} · {}",
                    tr!("bits.tongue"),
                    length(s.width - s.bit.as_ref().unwrap().clearance, unit)
                )
            } else {
                format!("✓  {}", tr!("bits.valid"))
            };
            ui.colored_label(color, message);
        });
    err.is_none()
}

fn preview(
    ui: &mut egui::Ui,
    s: &Settings,
    lib: &mut Library,
    unit: UnitSettings,
    height: f32,
    detail: &mut detail::Detail,
    speed: f64,
) {
    choose(
        ui,
        &mut lib.view,
        &[tr!("bits.detail"), tr!("bits.section"), tr!("bits.door")],
    );
    let sense = if lib.view == 0 {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), sense);
    ui.painter()
        .rect_filled(rect, 10, Palette::for_ui(ui).canvas);
    if contour(s, false).is_err() || !s.valid() {
        return;
    }
    if lib.view == 2 {
        art::door(ui, rect, s);
    } else {
        if lib.view == 0 {
            detail.show(ui, response, s, lib, speed);
        } else {
            art::joint(ui, rect, s, lib.gap, Some(unit));
        }
        if paired(s) {
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr!("bits.assembled")).clicked() {
                    lib.gap = 0.;
                }
                ui.spacing_mut().slider_width = (rect.width() - 205.).clamp(60., 180.);
                ui.add(egui::Slider::new(&mut lib.gap, 0. ..=1.).show_value(false));
                if ui.button(tr!("bits.exploded")).clicked() {
                    lib.gap = 1.;
                }
            });
        }
    }
}

pub(in crate::app) fn section(ui: &egui::Ui, rect: Rect, s: &Settings) {
    art::joint(ui, rect, s, 0.45, None);
}

impl Preferences {
    fn lookup(&self, key: Choice) -> Settings {
        match key {
            Choice::Set(i) => self.library.sets[i].clone(),
            Choice::Personal(i) => self.library.saved[i].clone(),
            Choice::Standard(profile) => self
                .brush_presets
                .iter()
                .find(|p| p.profile == profile)
                .cloned()
                .unwrap_or_else(|| Settings {
                    profile,
                    ..Default::default()
                }),
        }
    }

    fn catalog(&mut self, ui: &mut egui::Ui, dialog: &mut Dialog) {
        ui.add(
            egui::TextEdit::singleline(&mut dialog.search)
                .hint_text(tr!("bits.search"))
                .desired_width(f32::INFINITY),
        );
        let lib = &mut self.library;
        choose(
            ui,
            &mut lib.filter,
            &[tr!("shaping.both"), tr!("bits.sets"), tr!("bits.mine")],
        );
        let q = dialog.search.trim().to_lowercase();
        let mut picked = None;
        egui::ScrollArea::vertical()
            .id_salt("bit_catalog")
            .max_height(380.)
            .min_scrolled_height(380.)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut found = false;
                for (heading, items, custom) in [
                    (tr!("bits.matched"), lib.sets.as_slice(), false),
                    (tr!("bits.mine"), lib.saved.as_slice(), true),
                ] {
                    if !custom && lib.filter == 2 {
                        continue;
                    }
                    let mut first = true;
                    for (i, item) in items.iter().enumerate() {
                        let key = if custom {
                            Choice::Personal(i)
                        } else {
                            Choice::Set(i)
                        };
                        let subtitle = if paired(item) {
                            tr!("bits.pair")
                        } else {
                            tr!("bits.custom")
                        };
                        if (lib.filter == 1 && !paired(item))
                            || !format!("{} {subtitle}", name(item))
                                .to_lowercase()
                                .contains(&q)
                        {
                            continue;
                        }
                        if first {
                            workshop_controls::group_heading(ui, heading, None);
                            first = false;
                        }
                        found = true;
                        let r = workshop_controls::list_row(
                            ui,
                            "",
                            name(item),
                            subtitle,
                            lib.current == key,
                        );
                        let icon = Rect::from_center_size(
                            r.rect.left_center() + egui::vec2(19., 0.),
                            egui::vec2(34., 30.),
                        );
                        section(ui, icon, item);
                        if r.clicked() {
                            picked = Some(key);
                        }
                    }
                }
                let choices: Vec<_> = SHAPING_PROFILES
                    .into_iter()
                    .filter(|p| p.label().to_lowercase().contains(&q))
                    .collect();
                if lib.filter == 0 && !choices.is_empty() {
                    found = true;
                    workshop_controls::group_heading(
                        ui,
                        tr!("finish_settings.standard_formula"),
                        None,
                    );
                    let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.;
                    for row in choices.chunks(2) {
                        ui.horizontal(|ui| {
                            for &profile in row {
                                let key = Choice::Standard(profile);
                                let item = Settings {
                                    profile,
                                    ..Default::default()
                                };
                                if workshop_controls::tile(
                                    ui,
                                    profile.label(),
                                    lib.current == key,
                                    egui::vec2(width, 58.),
                                    |ui, rect, _| section(ui, rect.expand(4.), &item),
                                )
                                .clicked()
                                {
                                    picked = Some(key);
                                }
                            }
                        });
                    }
                }
                if !found {
                    ui.text_weak(tr!("bits.empty"));
                }
            });
        let plus = egui::Atom::paint(Vec2::splat(14.), |ui, a| {
            let center = a.rect.center();
            for dir in [Vec2::X, Vec2::Y] {
                ui.painter().line_segment(
                    [center - dir * 5., center + dir * 5.],
                    Stroke::new(1.5, a.fallback_text_color),
                );
            }
        });
        if ui
            .add_sized(
                [ui.available_width(), 32.],
                egui::Button::new((plus, tr!("bits.new"))),
            )
            .clicked()
        {
            dialog.edit = Some(Sketch::new(None, None));
        }
        if let Some(key) = picked {
            lib.current = key;
            dialog.working = self.lookup(key);
            dialog.error = None;
        }
    }
}

impl BenchUpApp {
    pub(in crate::app) fn open_profile_library(&mut self) {
        self.profile_dialog = Some(Dialog {
            working: self.router.lookup(self.router.library.current),
            ..Default::default()
        });
    }

    pub(super) fn copy_cut_to_library(&mut self, s: &Settings) {
        self.open_profile_library();
        self.profile_dialog.as_mut().unwrap().edit = Some(Sketch::new(Some(s), None));
    }

    pub(super) fn library_button(&mut self, ui: &mut egui::Ui) {
        let icon = egui::Atom::paint(Vec2::splat(17.), |ui, a| {
            crate::stroke_icons::paint(
                ui.painter(),
                a.rect,
                crate::stroke_icons::LAYERS,
                a.fallback_text_color,
            )
        });
        if ui
            .add_sized(
                [ui.available_width(), 32.],
                egui::Button::new((icon, tr!("bits.library"))),
            )
            .clicked()
        {
            self.open_profile_library();
        }
    }

    pub(in crate::app) fn profile_library_window(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.profile_dialog.take() else {
            return;
        };
        let unit = self.doc.display.units;
        let speed = self.general_settings.mouse_orbit_speed();
        let mut close = false;
        if let Some(mut sketch) = dialog.edit.take() {
            let mut cancel = false;
            let mut save = false;
            let response = Modal::new("bit_sketch", 940.).show(ctx, |modal| {
                modal.header(|ui| {
                    ui.text_heading(if sketch.index.is_some() {
                        tr!("bits.edit")
                    } else {
                        tr!("bits.new")
                    });
                    ui.text_weak(if paired(&sketch.draft) {
                        tr!("bits.pair")
                    } else {
                        tr!("bits.draw")
                    });
                });
                modal.body(|ui| {
                    sketch.show(
                        ui,
                        &mut self.router.library,
                        unit,
                        &mut dialog.detail,
                        speed,
                    );
                });
                modal.footer(|ui| {
                    cancel = ui.button(tr!("common.cancel")).clicked();
                    save = primary_button(
                        ui,
                        tr!("bits.save"),
                        sketch.draft.valid() && !name_input(&sketch.draft).trim().is_empty(),
                    )
                    .clicked();
                    if ui.button(tr!("bits.reset")).clicked() {
                        sketch.draft = sketch.original.clone();
                        sketch.point = 1;
                    }
                });
            });
            if save {
                let bit = bit_mut(&mut sketch.draft);
                bit.name = bit.name.trim().into();
                dialog.search.clear();
                dialog.working = sketch.draft.clone();
                self.router.library.save(sketch.index, sketch.draft);
            } else if !cancel && !response.should_close() {
                dialog.edit = Some(sketch);
            }
        } else if dialog.delete {
            let mut remove = false;
            let response = Modal::new("delete_bit", 400.).show(ctx, |modal| {
                modal.header(|ui| {
                    ui.text_heading(name(&dialog.working));
                });
                modal.body(|ui| {
                    ui.label(tr!("bits.delete"));
                });
                modal.footer(|ui| {
                    if ui.button(tr!("common.cancel")).clicked() {
                        dialog.delete = false;
                    }
                    remove = primary_button(ui, tr!("common.delete"), true).clicked();
                });
            });
            if remove && let Choice::Personal(i) = self.router.library.current {
                let lib = &mut self.router.library;
                lib.saved.remove(i);
                lib.current = Choice::Set(0);
                lib.filter = 0;
                dialog.search.clear();
                dialog.working = lib.sets[0].clone();
            }
            dialog.delete &= !remove && !response.should_close();
        } else {
            let mut pick = false;
            let mut apply = false;
            let mut valid = false;
            let edges = self.library_edges();
            let response = Modal::new("profile_library", 1160.).show(ctx, |modal| {
                modal.header(|ui| {
                    ui.text_heading(tr!("bits.library"));
                });
                modal.body(|ui| {
                    workshop_controls::controls(ui);
                    let available = ui.available_width();
                    let side = (available * 0.23).clamp(210., 264.);
                    ui.horizontal_top(|ui| {
                        ui.set_max_height(516.);
                        ui.vertical(|ui| {
                            ui.set_width(side);
                            self.router.catalog(ui, &mut dialog);
                        });
                        ui.separator();
                        let s = &mut dialog.working;
                        let lib = &mut self.router.library;
                        ui.vertical(|ui| {
                            ui.set_width((available - 2. * side - 38.).max(180.));
                            preview(ui, s, lib, unit, 386., &mut dialog.detail, speed);
                            if let Some(error) = &dialog.error {
                                ui.colored_label(ui.visuals().error_fg_color, error);
                            } else {
                                ui.text_weak(tr!("bits.note"));
                            }
                        });
                        ui.separator();
                        ui.vertical(|ui| {
                            ui.set_width(side);
                            ui.colored_label(
                                Palette::for_ui(ui).accent,
                                if paired(s) {
                                    tr!("bits.pair")
                                } else {
                                    tr!("router.profile")
                                },
                            );
                            ui.text_heading(name(s));
                            pass(ui, s);
                            let (rect, r) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 85.),
                                Sense::click(),
                            );
                            ui.painter()
                                .rect_filled(rect, 8, Palette::for_ui(ui).canvas);
                            section(ui, rect, s);
                            if r.clicked() {
                                lib.view = 1;
                            }
                            if paired(s) {
                                if matches!(lib.current, Choice::Set(_)) {
                                    dimensions(ui, s, unit);
                                } else {
                                    ui.label(format!(
                                        "{} × {} · {}",
                                        length(s.width, unit),
                                        length(s.depth, unit),
                                        length(s.offset, unit)
                                    ));
                                }
                            } else if s.bit.is_none() {
                                profile_dimensions(ui, unit, s, false);
                            } else {
                                ui.label(format!(
                                    "{} · {}",
                                    tr!("bits.cut"),
                                    length(s.depth, unit)
                                ));
                            }
                            if s.bit.is_some() {
                                ui.control_checkbox(&mut s.reverse, tr!("router.reverse"));
                            }
                            valid = status(ui, s, unit);
                            if valid {
                                match lib.current {
                                    Choice::Set(i) => lib.sets[i] = s.clone(),
                                    Choice::Personal(i) => lib.saved[i] = s.clone(),
                                    Choice::Standard(p) => {
                                        if let Some(preset) = self
                                            .router
                                            .brush_presets
                                            .iter_mut()
                                            .find(|a| a.profile == p)
                                        {
                                            *preset = s.clone();
                                        } else {
                                            self.router.brush_presets.push(s.clone());
                                        }
                                    }
                                }
                            }
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add_enabled(
                                        valid,
                                        egui::Button::new(tr!("context_menu.duplicate")),
                                    )
                                    .clicked()
                                {
                                    dialog.edit = Some(Sketch::new(Some(s), None));
                                }
                                if let Choice::Personal(i) = lib.current {
                                    if ui.button(tr!("router.edit")).clicked() {
                                        dialog.edit = Some(Sketch::new(Some(s), Some(i)));
                                    }
                                    if ui.button(tr!("common.delete")).clicked() {
                                        dialog.delete = true;
                                    }
                                }
                            });
                        });
                    });
                });
                modal.footer(|ui| {
                    close = ui.button(tr!("common.close")).clicked();
                    if !edges.is_empty() {
                        apply = primary_button(ui, tr!("bits.apply"), valid).clicked();
                    }
                    pick = primary_button(ui, tr!("bits.select"), valid).clicked();
                });
            });
            close |= response.should_close();
            if apply {
                close = self.apply_shaping_profile(edges, ctx, |settings| {
                    *settings = dialog.working.clone()
                });
                if !close {
                    dialog.error = self.notice.as_ref().map(|notice| notice.text.clone());
                }
            } else if pick {
                self.start_profile_picker(dialog.working.clone());
                close = true;
            }
        }
        if !close {
            self.profile_dialog = Some(dialog);
        }
    }
}

impl BenchUpApp {
    fn library_edges(&self) -> BTreeSet<u64> {
        // A grouped pick selects its owner in the document. The inspector
        // retains the actual rim edges for the same selection and scope.
        let editor = &self.router_editor;
        if !editor.picking
            && editor.selection == self.selected
            && editor.scope == self.doc.model.edit_context
            && !editor.draft.is_empty()
        {
            editor.draft.keys().copied().collect()
        } else {
            self.selected_route_edges()
        }
    }

    pub(in crate::app) fn choose_saved_profile(&mut self, i: usize, ctx: &egui::Context) {
        let settings = self.router.library.saved[i].clone();
        self.router.library.current = Choice::Personal(i);
        self.router.library.filter = 2;
        if self.router_editor.picking {
            self.router.settings = settings;
            return;
        }
        let edges = self.library_edges();
        if edges.is_empty() {
            self.arm_shaping_brush(Profile::Library);
            self.router.settings = settings;
        } else if self.apply_shaping_profile(edges, ctx, |s| *s = settings.clone()) {
            self.router.settings = settings;
        }
    }

    fn start_profile_picker(&mut self, s: Settings) {
        self.set_tool(Tool::Router);
        self.router.brush = true;
        self.router.settings = s;
        self.router_editor = Editor {
            picking: true,
            reveal: true,
            ..Default::default()
        };
    }

    pub(super) fn pick_profile_edge(&mut self, edge: u64, ctx: &egui::Context) {
        let Some(board) = Target::for_edge(&self.doc.model, edge) else {
            return;
        };
        if !self.route_edges_editable(ctx, board, &BTreeSet::from([edge])) {
            self.say(ctx, tr!("router.protected"));
            return;
        }
        let draft = &mut self.router_editor.draft;
        if draft.get(&edge) == Some(&self.router.settings) {
            draft.remove(&edge);
        } else {
            draft.insert(edge, self.router.settings.clone());
        }
    }

    fn apply_picked_profiles(&mut self, ctx: &egui::Context) -> bool {
        let mut boards = BTreeSet::new();
        for &edge in self.router_editor.draft.keys() {
            let Some(board) = Target::for_edge(&self.doc.model, edge) else {
                return false;
            };
            if !self.route_edges_editable(ctx, board, &BTreeSet::from([edge])) {
                self.say(ctx, tr!("router.protected"));
                return false;
            }
            boards.insert(self.doc.model.parent(edge));
        }
        if boards.is_empty() {
            return false;
        }
        self.validate_router_draft(ctx);
        let validation = self.router_editor.validation.as_ref().unwrap();
        if let Some((id, error)) = validation.result.errors.iter().find(|(id, _)| {
            self.doc.model.edges.contains_key(id) && boards.contains(&self.doc.model.parent(*id))
        }) {
            self.say(ctx, tr!("router.edge_error", id = id, error = error));
            return false;
        }
        self.commit_route_draft(tr!("router.applied"), ctx)
    }

    pub(super) fn profile_picker(&mut self, ui: &mut egui::Ui) {
        self.library_button(ui);
        let settings = &mut self.router.settings;
        ui.text_strong(name(settings));
        let last_pass = cope(settings);
        pass(ui, settings);
        if last_pass != cope(settings) {
            let lib = &mut self.router.library;
            let current = match lib.current {
                Choice::Set(i) => Some(&mut lib.sets[i]),
                Choice::Personal(i) => lib.saved.get_mut(i),
                Choice::Standard(_) => None,
            };
            if let Some(current) = current
                && paired(current)
                && name(current) == name(settings)
            {
                bit_mut(current).cope = cope(settings);
            }
        }
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 104.), Sense::hover());
        if settings.bit.is_some() {
            section(ui, rect, settings);
        } else {
            profile_icon(
                ui.painter(),
                rect.shrink(16.),
                settings.profile,
                Palette::for_ui(ui).ink,
                true,
            );
        }
        ui.text_weak(tr!("bits.pick_hint"));
        let count = self.router_editor.draft.len();
        let mut remove = None;
        if paired(settings) {
            let ends = self
                .router_editor
                .draft
                .values()
                .filter(|s| cope(s))
                .count();
            ui.label(format!(
                "{} · {}     {} · {}",
                tr!("bits.stick"),
                count - ends,
                tr!("bits.cope"),
                ends
            ));
        }
        self.outliner_hover.extend(self.router_editor.draft.keys());
        for (&edge, s) in &self.router_editor.draft {
            let part = self
                .doc
                .model
                .parent(edge)
                .and_then(|p| self.doc.model.objects.get(&p))
                .map_or("", |p| p.name.as_str());
            let label = format!("{}  {}", part, tr!("router.edge", id = edge));
            if workshop_controls::list_row(ui, "×", &label, &s.title(), true).clicked() {
                remove = Some(edge);
            }
        }
        if let Some(edge) = remove {
            self.router_editor.draft.remove(&edge);
        }
        ui.horizontal_wrapped(|ui| {
            let apply =
                primary_button(ui, &format!("{} ({count})", tr!("common.apply")), count > 0)
                    .clicked();
            if (apply && self.apply_picked_profiles(ui.ctx()))
                || ui.button(tr!("common.cancel")).clicked()
            {
                self.set_tool(Tool::Select);
            }
        });
    }
}

// Bisect the outgoing segment (incoming at the bottom anchor). Halving
// the parameter interval quarters the midpoint displacement of a quadratic.
fn split_segment(nodes: &mut Vec<Node>, point: usize) -> usize {
    let end = (point + 1).min(nodes.len() - 1);
    let (a, b) = (nodes[end - 1], nodes[end]);
    nodes[end].bend *= 0.25;
    nodes.insert(
        end,
        Node {
            depth: (a.depth + b.depth) * 0.5 + b.bend,
            height: (a.height + b.height) * 0.5,
            bend: b.bend * 0.25,
        },
    );
    end
}

fn name_input(s: &Settings) -> &str {
    &s.bit.as_ref().unwrap().name
}

impl Sketch {
    fn show(
        &mut self,
        ui: &mut egui::Ui,
        lib: &mut Library,
        unit: UnitSettings,
        detail: &mut detail::Detail,
        speed: f64,
    ) {
        let width = ui.available_width();
        let pair = paired(&self.draft);
        ui.horizontal_top(|ui| {
            ui.set_max_height(462.);
            ui.vertical(|ui| {
                ui.set_width((width - 300.).max(160.));
                if pair {
                    preview(ui, &self.draft, lib, unit, 332., detail, speed);
                } else {
                    ui.horizontal_wrapped(|ui| {
                        choose(
                            ui,
                            &mut lib.tool,
                            &[tr!("tools.move"), tr!("tools.line"), tr!("tools.arc")],
                        );
                        ui.separator();
                        let bit = bit_mut(&mut self.draft);
                        if let Pattern::Drawn(nodes) = &mut bit.pattern {
                            if ui
                                .add_enabled(nodes.len() < 64, egui::Button::new(tr!("bits.add")))
                                .clicked()
                            {
                                self.point = split_segment(nodes, self.point);
                            }
                            let interior = self.point > 0 && self.point + 1 < nodes.len();
                            let remove = ui
                                .add_enabled(interior, egui::Button::new(tr!("bits.remove")))
                                .on_disabled_hover_text(tr!("bits.anchors"));
                            let delete = interior
                                && !ui.ctx().egui_wants_keyboard_input()
                                && ui.input_mut(|i| {
                                    i.consume_key(egui::Modifiers::NONE, Key::Delete)
                                        || i.consume_key(egui::Modifiers::NONE, Key::Backspace)
                                });
                            if remove.clicked() || delete {
                                nodes.remove(self.point);
                                self.point -= 1;
                                self.dragging = false;
                            }
                        }
                    });
                    let bit = bit_mut(&mut self.draft);
                    if let Pattern::Drawn(nodes) = &mut bit.pattern {
                        art::draw(
                            ui,
                            nodes,
                            bit.stock,
                            &mut self.point,
                            &mut self.dragging,
                            lib,
                            unit,
                        );
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(art::WOOD, "■");
                        ui.label(tr!("bits.wood"));
                        ui.colored_label(art::RED, "■");
                        ui.label(tr!("bits.waste"));
                        ui.control_checkbox(&mut lib.snap, tr!("app.snap_to_grid"));
                    });
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(268.);
                ui.text_strong(tr!("bits.name"));
                ui.add(
                    egui::TextEdit::singleline(&mut bit_mut(&mut self.draft).name)
                        .char_limit(55)
                        .desired_width(f32::INFINITY),
                );
                ui.separator();
                if pair {
                    dimensions(ui, &mut self.draft, unit);
                } else {
                    self.properties(ui, unit);
                    if let Ok(path) = contour(&self.draft, false) {
                        self.draft.depth = path.iter().map(|p| p.x).fold(0., f64::max);
                        self.draft.width = stock(&self.draft);
                    }
                }
                ui.control_checkbox(&mut self.draft.reverse, tr!("router.reverse"));
                status(ui, &self.draft, unit);
            });
        });
    }

    fn properties(&mut self, ui: &mut egui::Ui, unit: UnitSettings) {
        let bit = bit_mut(&mut self.draft);
        let Pattern::Drawn(nodes) = &mut bit.pattern else {
            return;
        };
        let n = nodes.len();
        ui.horizontal(|ui| {
            if ui.button("‹").clicked() {
                self.point = (self.point + n - 1) % n;
            }
            ui.text_strong(format!("{} {} / {n}", tr!("pv.point"), self.point + 1));
            if ui.button("›").clicked() {
                self.point = (self.point + 1) % n;
            }
        });
        let node = &mut nodes[self.point];
        ui.add_enabled_ui(self.point + 1 < n, |ui| {
            field(ui, "x", tr!("bits.cut"), &mut node.depth, unit);
        });
        let movable = self.point > 0 && self.point + 1 < n;
        ui.add_enabled_ui(movable, |ui| {
            field(ui, "y", tr!("bits.top"), &mut node.height, unit);
        });
        if movable {
            let mut arc = usize::from(node.bend != 0.);
            choose(ui, &mut arc, &[tr!("tools.line"), tr!("tools.arc")]);
            if arc == 0 {
                node.bend = 0.;
            } else {
                if node.bend == 0. {
                    node.bend = 0.001;
                }
                field(ui, "bend", tr!("bits.bend"), &mut node.bend, unit);
            }
        }
        ui.separator();
        field(ui, "stock", tr!("bits.stock"), &mut bit.stock, unit);
        nodes.last_mut().unwrap().height = bit.stock;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shaping_profile_picker_validates_and_undoes_both_passes_together() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.main_section = MainSection::Shaping;
        let model = &mut app.doc.model;
        let mut edges = vec![];
        for x in [0., 1.] {
            let root = DVec3::X * x;
            let (a, b) = (DVec3::X * 0.35, DVec3::Y * 0.055);
            let mut piece = Model::default();
            piece
                .draw_polyline(&[root, root + a, root + a + b, root + b, root], false)
                .unwrap();
            piece
                .push_pull_along(*piece.faces.keys().next().unwrap(), DVec3::Z * 0.01905)
                .unwrap();
            let ids = model.paste_entities(&piece, DVec3::ZERO);
            let board = model.make_object(&ids, false, "Frame").unwrap();
            edges.push(
                *model.objects[&board]
                    .entities
                    .iter()
                    .find(|id| {
                        model.edges.get(id).is_some_and(|edge| {
                            let (p, q) = model.points(edge);
                            p.z.abs() < 1e-7
                                && q.z.abs() < 1e-7
                                && (p.distance(q) - if x == 0. { 0.35 } else { 0.055 }).abs() < 1e-7
                        })
                    })
                    .unwrap(),
            );
        }
        app.start_profile_picker(Settings::matched_bit(Pattern::Shaker));
        app.pick_profile_edge(edges[0], &ctx);
        bit_mut(&mut app.router.settings).cope = true;
        app.pick_profile_edge(edges[1], &ctx);
        assert!(app.doc.model.routes.is_empty());
        app.doc
            .model
            .locked
            .insert(app.doc.model.parent(edges[1]).unwrap());
        assert!(!app.apply_picked_profiles(&ctx));
        assert!(app.doc.model.routes.is_empty());
        app.doc.model.locked.clear();
        assert!(app.apply_picked_profiles(&ctx));
        assert!(!cope(&app.doc.model.routes[&edges[0]]));
        assert!(cope(&app.doc.model.routes[&edges[1]]));
        assert_eq!(app.doc.history.position(), 1);
        assert!(app.doc.history.undo(&mut app.doc.model));
        assert!(app.doc.model.routes.is_empty());
    }

    #[test]
    fn shaping_add_point_preserves_curves_and_endpoints() {
        let mut s = Sketch::new(None, None).draft;
        let Pattern::Drawn(nodes) = &mut bit_mut(&mut s).pattern else {
            unreachable!()
        };
        let samples: Vec<_> = nodes[0].segment_to(nodes[1]).collect();
        assert_eq!(split_segment(nodes, 0), 1);
        let split = nodes[0]
            .segment_to(nodes[1])
            .chain(nodes[1].segment_to(nodes[2]));
        for (a, b) in samples.iter().zip(split.skip(1).step_by(2)) {
            assert!(a.distance(b) < 1e-12);
        }
        let last = nodes.len() - 1;
        let anchor = nodes[last];
        assert_eq!(split_segment(nodes, last), last);
        assert_eq!(nodes[last + 1], anchor);
        assert!(s.valid());
    }

    #[test]
    fn shaping_detail_has_closed_solids_for_both_passes_and_drawings() {
        for s in [
            Settings::matched_bit(Pattern::Shaker),
            Settings::matched_bit(Pattern::Ogee),
            Sketch::new(None, None).draft,
        ] {
            let triangles = detail::mesh(&s, 0.8).unwrap();
            for part in 0..=u32::from(paired(&s)) {
                let mut edges = BTreeMap::new();
                let mut highlighted = false;
                for t in triangles.iter().filter(|t| t.part == part) {
                    highlighted |= t.outline >> 3 != 0;
                    for i in 0..3 {
                        let a = t.vertices[i].to_array().map(f64::to_bits);
                        let b = t.vertices[(i + 1) % 3].to_array().map(f64::to_bits);
                        *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
                    }
                }
                assert!(highlighted);
                assert!(edges.values().all(|&n| n == 2));
            }
        }
    }

    #[test]
    fn shaping_saved_profile_applies_to_inspected_edge_and_survives_undo() {
        let ctx = egui::Context::default();
        let doc =
            crate::project_files::decode(include_bytes!("../../../assets/start/side-table.bup"))
                .unwrap();
        let mut app = BenchUpApp::with_document(doc, None, true);
        app.main_section = MainSection::Shaping;
        let settings = Sketch::new(None, None).draft;
        app.router.library.save(None, settings.clone());
        let edge = 549;
        app.inspect_router_edge(edge, &ctx);
        app.choose_saved_profile(0, &ctx);
        let saved = &app.doc.model.routes[&edge];
        assert_eq!(saved, &settings);
        assert_eq!(app.router.library.matching(saved), Some(0));
        assert_eq!(
            shaping_feature_title(saved, app.doc.display.units),
            name(&settings)
        );
        assert!(app.doc.history.undo(&mut app.doc.model));
        assert!(!app.doc.model.routes.contains_key(&edge));
        assert_eq!(app.router.library.saved, [settings]);
    }

    #[test]
    fn shaping_standard_copies_are_valid_drawings() {
        for profile in SHAPING_PROFILES {
            let s = Settings {
                profile,
                ..Default::default()
            };
            let sketch = Sketch::new(Some(&s), None);
            assert!(sketch.draft.valid(), "{profile:?}");
            assert_eq!(contour(&s, false), contour(&sketch.draft, false));
        }
    }
}
