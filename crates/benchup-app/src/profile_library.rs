//! Personal router bits live in inspector preferences. A project receives a
//! snapshot only when a validated group of edge cuts is committed.
use super::*;
use crate::app::viewports::quick_views;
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
        // Retired Door (2) and unknown views fall back to 3D detail.
        if self.view > 1 {
            self.view = 0;
        }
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
    }
}

#[derive(Default)]
pub(in crate::app) struct Dialog {
    // Search and category last only until the library closes.
    search: String,
    filter: usize,
    edit: Option<Sketch>,
    delete: bool,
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
    let size = egui::vec2(ui.available_width(), height);
    let (mut rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, 10, Palette::for_ui(ui).canvas);

    // Keep the view strip inside the canvas, outside the orbit hit area.
    let mut bar = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink(8.))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    quick_views::view_strip(&mut bar, |ui| {
        if quick_views::view_button(
            ui,
            tr!("bits.detail"),
            lib.view == 0,
            Some(quick_views::cube_icon),
        )
        .clicked()
        {
            lib.view = 0;
        }
        if quick_views::view_button(ui, tr!("bits.section"), lib.view == 1, None).clicked() {
            lib.view = 1;
        }
    });
    rect.min.y = bar.min_rect().bottom();
    if contour(s, false).is_err() || !s.valid() {
        return;
    }
    if lib.view == 0 {
        let response = ui.interact(rect, ui.scope_id().with("profile_orbit"), Sense::click_and_drag());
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

pub(in crate::app) fn section(ui: &egui::Ui, rect: Rect, s: &Settings) {
    art::joint(ui, rect, s, 0.45, None);
}

const ACTION_HEIGHT: f32 = 32.;
const DIVIDER: f32 = 7.;

// Reserve the same bottom row on both sides, independent of content length.
fn sidebar_scroll(ui: &egui::Ui, id: &str, divider: bool) -> egui::ScrollArea {
    let gap = ui.spacing().item_spacing.y;
    let reserved = ACTION_HEIGHT + gap + if divider { 1. + gap } else { 0. };
    egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height((ui.available_height() - reserved).max(1.))
        .auto_shrink([false, false])
}

// Give each label its natural width and share the remaining space evenly.
fn button_widths<const N: usize>(ui: &egui::Ui, labels: [&str; N]) -> [f32; N] {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let widths = labels.map(|label| {
        ui.painter()
            .layout_no_wrap(label.into(), font.clone(), Color32::WHITE)
            .size()
            .x
    });
    let available = ui.available_width() - ui.spacing().item_spacing.x * (N - 1) as f32;
    let extra = (available - widths.iter().sum::<f32>()) / N as f32;
    let mut widths = widths.map(|w| (w + extra).round());
    // Absorb rounding in the last segment so the row meets both edges.
    widths[N - 1] += available - widths.iter().sum::<f32>();
    widths
}

fn point_button(label: &str, add: bool) -> egui::Button<'_> {
    let icon = egui::Atom::paint(Vec2::splat(14.), move |ui, args| {
        let center = args.rect.center();
        let line = |dir: Vec2| {
            ui.painter().line_segment(
                [center - dir * 5., center + dir * 5.],
                Stroke::new(1.5, args.fallback_text_color),
            );
        };
        line(Vec2::X);
        if add {
            line(Vec2::Y);
        }
    });
    egui::Button::new((icon, label))
}

fn point_arrow(ui: &mut egui::Ui, width: f32, next: bool) -> bool {
    let label = if next {
        tr!("bits.next")
    } else {
        tr!("bits.previous")
    };
    let icon = egui::Atom::paint(Vec2::splat(16.), move |ui, args| {
        let path = if next {
            "M9 5l7 7-7 7"
        } else {
            "M15 5l-7 7 7 7"
        };
        crate::stroke_icons::paint(ui.painter(), args.rect, path, args.fallback_text_color);
    });
    ui.add_sized([width, ACTION_HEIGHT], egui::Button::new(icon))
        .accessible_name(label)
        .on_hover_text(label)
        .clicked()
}

impl Dialog {
    fn actions(&mut self, ui: &mut egui::Ui, choice: Choice, valid: bool) {
        let labels = [
            tr!("context_menu.duplicate"),
            tr!("router.edit"),
            tr!("common.delete"),
        ];
        let widths = if matches!(choice, Choice::Personal(_)) {
            button_widths(ui, labels)
        } else {
            [ui.available_width(), 0., 0.]
        };
        let button = |ui: &mut egui::Ui, i: usize| {
            ui.add_sized(
                [widths[i], ACTION_HEIGHT],
                egui::Button::new(labels[i]).truncate(),
            )
        };
        if ui.add_enabled_ui(valid, |ui| button(ui, 0)).inner.clicked() {
            self.edit = Some(Sketch::new(Some(&self.working), None));
        }
        if let Choice::Personal(i) = choice {
            if button(ui, 1).clicked() {
                self.edit = Some(Sketch::new(Some(&self.working), Some(i)));
            }
            if button(ui, 2).clicked() {
                self.delete = true;
            }
        }
    }
}

impl Preferences {
    fn library_body(
        &mut self,
        ui: &mut egui::Ui,
        dialog: &mut Dialog,
        unit: UnitSettings,
        speed: f64,
    ) -> bool {
        workshop_controls::controls(ui);
        let available = ui.available_width().max(840.);
        let height = ui.available_height().max(350.);
        let side = (available * 0.23).round().clamp(252., 300.);
        let middle = available - 2. * side - 4. * ui.spacing().item_spacing.x - 2. * DIVIDER;
        ui.horizontal_top(|ui| {
            ui.set_height(height);
            ui.vertical(|ui| {
                ui.set_width(side);
                self.catalog(ui, dialog);
            });
            ui.add(egui::Separator::default().vertical().spacing(DIVIDER));
            let s = &dialog.working;
            let lib = &mut self.library;
            ui.vertical(|ui| {
                ui.set_width(middle);
                let reserve = if paired(s) { 84. } else { 50. };
                preview(
                    ui,
                    s,
                    lib,
                    unit,
                    height - reserve,
                    &mut dialog.detail,
                    speed,
                );
                ui.text_weak(tr!("bits.note"));
            });
            ui.add(egui::Separator::default().vertical().spacing(DIVIDER));

            ui.vertical(|ui| {
                ui.set_width(side);
                let valid = sidebar_scroll(ui, "bit_settings", true)
                    .show(ui, |ui| self.profile_details(ui, &mut dialog.working, unit))
                    .inner;
                ui.add(egui::Separator::default().horizontal().spacing(1.));
                ui.horizontal(|ui| dialog.actions(ui, self.library.current, valid));
                valid
            })
            .inner
        })
        .inner
    }

    fn profile_details(&mut self, ui: &mut egui::Ui, s: &mut Settings, unit: UnitSettings) -> bool {
        let lib = &mut self.library;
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
        let (rect, r) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 85.), Sense::click());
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
            ui.label(format!("{} · {}", tr!("bits.cut"), length(s.depth, unit)));
        }
        if s.bit.is_some() {
            ui.control_checkbox(&mut s.reverse, tr!("router.reverse"));
        }

        let valid = status(ui, s, unit);
        if valid {
            match lib.current {
                Choice::Set(i) => lib.sets[i] = s.clone(),
                Choice::Personal(i) => lib.saved[i] = s.clone(),
                Choice::Standard(_) => self.remember_preset(s.clone()),
            }
        }
        valid
    }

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
        sidebar::search_field(
            ui,
            tr!("bits.search"),
            egui::TextEdit::singleline(&mut dialog.search),
        );
        let lib = &mut self.library;
        workshop_controls::group(ui, |ui| {
            let filters = [tr!("shaping.both"), tr!("bits.sets"), tr!("bits.mine")];
            let widths = button_widths(ui, filters);
            for (i, label) in filters.into_iter().enumerate() {
                if ui
                    .add_sized(
                        [widths[i], 28.],
                        egui::Button::selectable(dialog.filter == i, label).truncate(),
                    )
                    .on_hover_text(label)
                    .clicked()
                {
                    dialog.filter = i;
                }
            }
        });
        let q = dialog.search.trim().to_lowercase();
        let mut picked = None;
        sidebar_scroll(ui, "bit_catalog", false).show(ui, |ui| {
            let mut found = false;
            for (heading, items, custom) in [
                (tr!("bits.matched"), lib.sets.as_slice(), false),
                (tr!("bits.mine"), lib.saved.as_slice(), true),
            ] {
                if !custom && dialog.filter == 2 {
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
                    if (dialog.filter == 1 && !paired(item))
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
            if dialog.filter == 0 && !choices.is_empty() {
                found = true;
                workshop_controls::group_heading(ui, tr!("finish_settings.standard_formula"), None);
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
        if ui
            .add_sized(
                [ui.available_width(), ACTION_HEIGHT],
                point_button(tr!("bits.new"), true),
            )
            .clicked()
        {
            dialog.edit = Some(Sketch::new(None, None));
        }
        if let Some(key) = picked {
            lib.current = key;
            dialog.working = self.lookup(key);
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
                dialog.filter = 0;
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
                dialog.filter = 0;
                dialog.search.clear();
                dialog.working = lib.sets[0].clone();
            }
            dialog.delete &= !remove && !response.should_close();
        } else {
            let mut select = false;
            let mut valid = false;
            let response =
                Modal::new("profile_library", 1160.)
                    .resizable(true)
                    .show(ctx, |modal| {
                        modal.header(|ui| {
                            ui.text_heading(tr!("bits.library"));
                        });
                        modal.body_with_scroll(
                            egui::ScrollArea::both().id_salt("profile_columns"),
                            |ui| {
                                valid = self.router.library_body(ui, &mut dialog, unit, speed);
                            },
                        );
                        modal.footer(|ui| {
                            close = ui.button(tr!("common.close")).clicked();
                            select = primary_button(ui, tr!("tools.select"), valid).clicked();
                        });
                    });
            close |= response.should_close();
            if select {
                self.arm_shaping_settings(dialog.working.clone());
                close = true;
            }
        }
        if !close {
            self.profile_dialog = Some(dialog);
        }
    }

    pub(in crate::app) fn arm_saved_profile(&mut self, i: usize) {
        self.router.library.current = Choice::Personal(i);
        self.arm_shaping_settings(self.router.library.saved[i].clone());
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
                                .add_enabled(nodes.len() < 64, point_button(tr!("bits.add"), true))
                                .clicked()
                            {
                                self.point = split_segment(nodes, self.point);
                            }
                            let interior = self.point > 0 && self.point + 1 < nodes.len();
                            let remove = ui
                                .add_enabled(interior, point_button(tr!("bits.remove"), false))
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
            let width = (ui.available_width() * 0.24).round();
            let center = ui.available_width() - 2. * (width + ui.spacing().item_spacing.x);
            if point_arrow(ui, width, false) {
                self.point = (self.point + n - 1) % n;
            }
            ui.allocate_ui_with_layout(
                egui::vec2(center, ACTION_HEIGHT),
                egui::Layout::centered_and_justified(egui::Direction::TopDown),
                |ui| {
                    ui.text_strong(format!("{} {} / {n}", tr!("pv.point"), self.point + 1));
                },
            );
            if point_arrow(ui, width, true) {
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
    fn shaping_library_reopens_unfiltered_and_retires_door_view() {
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut library: Library = serde_json::from_str(r#"{"filter":2,"view":2}"#).unwrap();
        library.sanitize();
        assert_eq!(library.view, 0);
        library.view = 1;
        library.save(None, Sketch::new(None, None).draft);
        app.router.library = library;
        for filter in [1, 2] {
            app.open_profile_library();
            let dialog = app.profile_dialog.as_mut().unwrap();
            dialog.filter = filter;
            dialog.search = "trim".into();
            app.open_profile_library();
            let dialog = app.profile_dialog.take().unwrap();
            assert_eq!(dialog.filter, 0);
            assert!(dialog.search.is_empty());
            assert_eq!(dialog.working, app.router.library.saved[0]);
            assert_eq!(app.router.library.view, 1);
        }
    }

    #[test]
    fn shaping_library_select_arms_tool_without_applying_or_replacing_inspector() {
        let ctx = egui::Context::default();
        let doc =
            crate::project_files::decode(include_bytes!("../../../assets/start/side-table.bup"))
                .unwrap();
        let mut app = BenchUpApp::with_document(doc, None, true);
        app.main_section = MainSection::Shaping;
        app.inspect_router_edge(549, &ctx);
        let selection = app.selected.clone();
        let draft = app.router_editor.draft.clone();
        let mut settings = Settings::matched_bit(Pattern::Ogee);
        bit_mut(&mut settings).cope = true;
        app.arm_shaping_settings(settings.clone());
        assert_eq!(app.shaping_brush_profile(), Some(Profile::Library));
        assert_eq!(app.router.settings, settings);
        assert_eq!(app.selected, selection);
        assert_eq!(app.router_editor.draft, draft);
        assert!(app.doc.model.routes.is_empty());
        assert!(app.doc.history.is_empty());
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
    fn shaping_saved_profile_leaves_inspected_edge_intact_until_applied() {
        let ctx = egui::Context::default();
        let doc =
            crate::project_files::decode(include_bytes!("../../../assets/start/side-table.bup"))
                .unwrap();
        let mut app = BenchUpApp::with_document(doc, None, true);
        app.main_section = MainSection::Shaping;
        let settings = Sketch::new(None, None).draft;
        app.router.library.save(None, settings.clone());
        let edge = 549;
        app.set_tool(Tool::Clean);
        app.inspect_router_edge(edge, &ctx);
        let selection = app.selected.clone();
        let draft = app.router_editor.draft.clone();
        app.arm_saved_profile(0);
        assert_eq!(app.shaping_brush_profile(), Some(Profile::Library));
        assert_eq!(app.router.settings, settings);
        assert!(!app.router.shaping_clean);
        assert_eq!(app.selected, selection);
        assert_eq!(app.router_editor.draft, draft);
        assert!(app.doc.model.routes.is_empty());
        assert!(app.doc.history.is_empty());

        app.router_editor.draft.insert(edge, settings.clone());
        assert!(app.apply_router_profile(&ctx));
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
