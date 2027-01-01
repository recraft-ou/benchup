use super::*;
#[path = "profile_library.rs"]
pub(super) mod library;
use benchup_core::UnitSettings;
use benchup_core::{
    router::{Profile, Settings},
    tr,
};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    // Expansion uses the shared "router" section key. Serde ignores the old
    // standalone panel's `open` field when loading existing preferences.
    pub settings: Settings,
    pub library: library::Library,
    pub brush: bool,
    pub shaping_orbit: bool,
    pub shaping_clean: bool,
    pub drill: bool,
    pub grid: drill_grid::Grid,
    pub diameter: f64,
    pub drill_depth: f64,
    pub through: bool,
    brush_presets: Vec<Settings>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            brush: false,
            library: Default::default(),
            shaping_orbit: false,
            shaping_clean: false,
            drill: false,
            grid: Default::default(),
            diameter: 0.008,
            drill_depth: 0.012,
            through: true,
            brush_presets: Vec::new(),
            settings: Settings {
                profile: Profile::None,
                ..Default::default()
            },
        }
    }
}

impl Preferences {
    pub(super) fn sanitize(&mut self) {
        self.grid.sanitize();
        self.library.sanitize();
        if !Settings::SIZE.contains(&self.diameter) {
            self.diameter = Self::default().diameter;
        }
        if !Settings::SIZE.contains(&self.drill_depth) {
            self.drill_depth = Self::default().drill_depth;
        }
        if !self.settings.valid() {
            self.settings = Settings::default();
        }
        self.brush_presets
            .retain(|preset| SHAPING_PROFILES.contains(&preset.profile) && preset.valid());
    }

    fn select_profile(&mut self, profile: Profile) {
        self.settings = self
            .brush_presets
            .iter()
            .find(|preset| preset.profile == profile)
            .cloned()
            .unwrap_or_else(|| {
                if self.settings.profile == profile {
                    self.settings.clone()
                } else {
                    Settings {
                        profile,
                        ..Settings::default()
                    }
                }
            });
    }

    fn remember_brush(&mut self, settings: Settings) {
        self.settings = settings.clone();
        self.remember_preset(settings);
    }

    fn remember_preset(&mut self, settings: Settings) {
        if let Some(preset) = self
            .brush_presets
            .iter_mut()
            .find(|preset| preset.profile == settings.profile)
        {
            *preset = settings;
        } else {
            self.brush_presets.push(settings);
        }
    }
}

#[derive(Default)]
struct ProfileInteraction {
    activated: bool,
}

fn apply_draft(model: &mut Model, draft: &BTreeMap<u64, Settings>) {
    for (&edge, settings) in draft {
        if settings.profile == Profile::None {
            model.routes.remove(&edge);
        } else {
            model.routes.insert(edge, settings.clone());
        }
    }
}

#[derive(Default)]
pub(super) struct Editor {
    pub(super) drill: Option<drill::Draft>,
    pub(super) last_drill_target: Option<drill::Placement>,
    pub(super) adjusting_drill: bool,
    pub(super) active: bool,
    pub(super) reveal: bool,
    pub(super) scroll_to: bool,
    duplicate: Option<Settings>,
    selection: BTreeSet<u64>,
    board: Option<Target>,
    scope: Option<u64>,
    rims: Option<(u64, [BTreeSet<u64>; 2])>,
    section: Option<(u64, u64, Settings, Option<RimSection>)>,
    surface: bool,
    surface_revision: Option<u64>,
    original: BTreeMap<u64, Option<Settings>>,
    draft: BTreeMap<u64, Settings>,
    validation: Option<Validation>,
}

/// A grouped piece or the loose geometry at the document root. This is editor
/// state only; machining settings stay attached to their original document edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Loose,
    Object(u64),
}

impl Target {
    fn for_edge(model: &Model, edge: u64) -> Option<Self> {
        model
            .edges
            .contains_key(&edge)
            .then(|| model.parent(edge).map_or(Self::Loose, Self::Object))
    }

    fn protected(self, model: &Model, edges: &BTreeSet<u64>) -> bool {
        if model.locked.is_empty() {
            return false;
        }
        match self {
            Self::Object(id) => model.selection_protected(&BTreeSet::from([id])),
            Self::Loose => edges.iter().any(|edge| {
                model
                    .route_entities(*edge)
                    .is_ok_and(|ids| model.selection_protected(&ids))
            }),
        }
    }
}

struct Validation {
    candidate: Model,
    source: (u64, Option<u64>, JoineryScope),
    draft: BTreeMap<u64, Settings>,
    result: benchup_core::joinery::GeometryEvaluation,
}

pub(super) fn size_field(ui: &mut egui::Ui, units: UnitSettings, id: &str, label: &str, meters: &mut f64) {
    crate::inspector_table::inspector_field(ui, id, label, |ui| ui.add(size_input(meters, units)));
}

pub(super) fn size_input(meters: &mut f64, units: UnitSettings) -> egui::DragValue<'_> {
    precision::length_drag(meters, units).range(Settings::SIZE)
}

fn angle_input(degrees: &mut f64, units: UnitSettings) -> egui::DragValue<'_> {
    precision::angle_drag(degrees, units).range(Settings::ANGLE)
}

pub(super) fn shaping_feature_title(settings: &Settings, units: UnitSettings) -> String {
    if settings.bit.is_some() { return settings.title(); }
    let width = units.format_workshop_length(settings.width);
    format!("{} · {width}", settings.profile.label())
}

fn thickness_axis(size: DVec3) -> usize {
    if size.z <= size.x && size.z <= size.y {
        2
    } else if size.y <= size.x {
        1
    } else {
        0
    }
}

struct RimSection {
    thickness: f64,
    cuts: [Option<Settings>; 2],
    active: usize,
}

impl RimSection {
    fn flat_left(&self) -> f64 {
        (self.thickness - self.cuts.iter().flatten().map(|s| s.width).sum::<f64>()).max(0.)
    }
}

/// Find the opposing edge on the same planar side of the board. For profiles
/// with equal take-up on both faces, edge orientation cannot change the flat.
fn rim_section(model: &Model, edge: u64, settings: Settings) -> Option<RimSection> {
    const EPS: f64 = 1e-7;
    let symmetric = |settings: &Settings| {
        matches!(
            settings.profile,
            Profile::Roundover | Profile::Chamfer | Profile::Cove
        )
    };
    if !symmetric(&settings) {
        return None;
    }
    let part = model.route_board(edge)?;
    let frame = model.joinery_frame(part).ok()?;
    let (lo, hi) = frame.bounds(model, part)?;
    let axis = thickness_axis(hi - lo);
    let (a, b) = model.points(model.edges.get(&edge)?);
    let active = [hi[axis], lo[axis]].into_iter().position(|plane| {
        [a, b]
            .into_iter()
            .all(|point| (frame.local(point)[axis] - plane).abs() < EPS)
    })?;
    let thickness = hi[axis] - lo[axis];
    if thickness <= EPS {
        return None;
    }
    let mut vertical = DVec3::ZERO;
    vertical[axis] = if active == 0 { -thickness } else { thickness };
    let opposite = frame.world(vertical);
    let [c, d] = [a + opposite, b + opposite];
    let stock = &model.objects[&part];
    // Require a rectangular cross section at this edge, including the two
    // perpendicular faces and a continuous side to the opposite rim.
    let direction = opposite.normalize();
    let face_normals = stock
        .entities
        .iter()
        .filter_map(|id| model.faces.get(id))
        .filter(|face| {
            [a, b, (a + b) * 0.5]
                .into_iter()
                .all(|p| model.face_contains(face, p, true))
        })
        .filter_map(|face| {
            benchup_core::faces::plane(model, &face.vertices).map(|plane| (face, plane.normal))
        });
    let mut top = false;
    let mut side = false;
    for (face, normal) in face_normals {
        let dot = direction.dot(normal).abs();
        top |= dot > 1. - EPS;
        side |= dot < EPS
            && [c, d, (c + d) * 0.5, (a + d) * 0.5]
                .into_iter()
                .all(|p| model.face_contains(face, p, true));
    }
    if !top || !side {
        return None;
    }
    let matching = stock
        .entities
        .iter()
        .filter_map(|id| model.edges.get(id))
        .find(|edge| {
            let (a, b) = model.points(edge);
            let close = |p: DVec3, q: DVec3| p.distance_squared(q) < EPS * EPS;
            (close(a, c) && close(b, d)) || (close(a, d) && close(b, c))
        })?;
    let mut cuts = [None, None];
    cuts[active] = Some(settings);
    if let Some(opposite) = model.routes.get(&matching.id) {
        if !symmetric(opposite) || model.route_on_surface(matching.id) {
            return None;
        }
        cuts[1 - active] = Some(opposite.clone());
    }
    if cuts.iter().flatten().map(|s| s.width).sum::<f64>() > thickness {
        return None;
    }
    Some(RimSection {
        thickness,
        cuts,
        active,
    })
}

fn paint_rim_section(
    units: UnitSettings,
    painter: &egui::Painter,
    area: Rect,
    section: &RimSection,
    colors: ControlPalette,
    active: Color32,
) {
    let right = area.right() - 54.;
    let left = area.left() + 36.;
    let height = 54.;
    let scale = height as f64 / section.thickness;
    let join = section.cuts[0].as_ref().map_or(0., |cut| cut.width) + section.flat_left() * 0.5;
    let mid_y = area.center().y - height * 0.5 + (join * scale) as f32;
    let mut outline = Vec::new();
    let mut mesh = egui::Mesh::default();
    let wood = Color32::from_rgb(121, 81, 54);
    let mut paths = Vec::new();
    for (i, settings) in section.cuts.iter().enumerate() {
        let y = area.center().y + if i == 0 { -height * 0.5 } else { height * 0.5 };
        let boundary = settings.as_ref()
            .and_then(|s| s.square_corner_boundary().ok())
            .unwrap_or_default();
        let at = |x: f64, depth: f64| {
            egui::pos2(
                right - (x * scale) as f32,
                y + (depth * scale) as f32 * if i == 0 { 1. } else { -1. },
            )
        };
        let mut curve: Vec<_> = boundary
            .into_iter()
            .map(|point| at(point.x, point.y))
            .collect();
        curve.reverse();
        let mut band = vec![egui::pos2(left, y)];
        if curve.is_empty() {
            band.push(egui::pos2(right, y));
        } else {
            band.extend(&curve);
            paths.push((i, curve));
        }
        for span in band.windows(2) {
            let base = mesh.vertices.len() as u32;
            for point in [
                span[0],
                span[1],
                egui::pos2(span[1].x, mid_y),
                egui::pos2(span[0].x, mid_y),
            ] {
                mesh.colored_vertex(point, wood);
            }
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base, base + 2, base + 3);
        }
        if i == 1 {
            band.reverse();
        }
        outline.extend(band);
    }
    painter.add(egui::Shape::mesh(mesh));
    painter.add(egui::Shape::closed_line(
        outline,
        Stroke::new(1., colors.ink),
    ));
    for (i, points) in paths {
        let color = if i == section.active {
            active
        } else {
            colors.muted
        };
        let anchor = points[points.len() / 2];
        let label = egui::pos2(
            right + 12.,
            area.center().y + if i == 0 { -38. } else { 38. },
        );
        painter.add(egui::Shape::line(points, Stroke::new(1.7, color)));
        painter.line_segment([anchor, label], Stroke::new(1., color));
        painter.text(
            label + egui::vec2(2., 0.),
            Align2::LEFT_CENTER,
            units.format_workshop_length(section.cuts[i].as_ref().unwrap().width),
            FontId::proportional(text_size::TINY),
            color,
        );
    }
    let dim = left - 14.;
    let [top, bottom] = [
        area.center().y - height * 0.5,
        area.center().y + height * 0.5,
    ];
    let stroke = Stroke::new(1., colors.muted);
    for y in [top, bottom] {
        painter.hline(dim - 3. ..=dim + 3., y, stroke);
    }
    painter.vline(dim, top..=bottom, stroke);
    painter.text(
        egui::pos2(dim - 4., area.bottom() - 4.),
        Align2::LEFT_BOTTOM,
        units.format_workshop_length(section.thickness),
        FontId::proportional(text_size::TINY),
        colors.muted,
    );
}

pub(super) const SHAPING_PROFILES: [Profile; 8] = [
    Profile::Roundover,
    Profile::Chamfer,
    Profile::Cove,
    Profile::Ogee,
    Profile::Bevel,
    Profile::Rabbet,
    Profile::Groove,
    Profile::Bead,
];

pub(super) enum ShapingMenuAction {
    Edit,
    SetProfile(Profile),
}

fn shaping_profile_menu(ui: &mut egui::Ui, current: Option<Profile>) -> Option<Profile> {
    let mut chosen = None;
    BenchUpApp::menu_submenu(ui, tr!("shaping.routing"), Some("router"), |ui| {
        chosen = profile_menu_items(ui, current);
    });
    chosen
}

pub(super) fn profile_menu_items(ui: &mut egui::Ui, current: Option<Profile>) -> Option<Profile> {
    let mut chosen = None;
    for profile in SHAPING_PROFILES {
        let icon = egui::Atom::paint(egui::Vec2::splat(ui.spacing().icon_width), move |ui, args| {
            profile_tile_icon(ui.painter(), args.rect, profile, args.fallback_text_color);
        });
        let item = egui::Button::new((icon, profile.label()))
            .gap(ui.spacing().icon_spacing)
            .selected(current == Some(profile));
        if ui.add(item).menu_activated() {
            chosen = Some(profile);
        }
    }
    chosen
}

fn profile_grid(ui: &mut egui::Ui, current: &mut Profile) -> ProfileInteraction {
    let mut interaction = ProfileInteraction::default();
    let profiles = &Profile::ALL;
    let colors = Palette::for_ui(ui);
    let spacing = ui.spacing().item_spacing.x;
    let min_width = 145.;
    let columns = ((ui.available_width() + spacing) / (min_width + spacing))
        .floor()
        .clamp(1., 3.) as usize;
    let width = ((ui.available_width() - spacing * (columns - 1) as f32) / columns as f32).max(1.);
    let mut responses = Vec::new();
    ui.push_id("route_profile", |ui| {
        let split = usize::from(profiles.first() == Some(&Profile::None));
        for row in profiles[..split]
            .chunks(1)
            .chain(profiles[split..].chunks(columns))
        {
            let width = if row[0] == Profile::None {
                ui.available_width()
            } else {
                width
            };
            ui.horizontal(|ui| {
                for &profile in row {
                    let mut response = ui
                        .push_id(profile as u8, |ui| {
                            ui.add_sized(
                                [
                                    width,
                                    if profile == Profile::None { 48. } else { 111. },
                                ],
                                egui::Button::new("").selected(*current == profile),
                            )
                        })
                        .inner
                        .on_hover_text(profile.label());
                    if response.clicked() {
                        *current = profile;
                        interaction.activated = true;
                        response.mark_changed();
                    }
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::RadioButton,
                            ui.is_enabled(),
                            *current == profile,
                            profile.label(),
                        )
                    });
                    if ui.is_rect_visible(response.rect) {
                        let p = ui.painter().with_clip_rect(response.rect.shrink(3.));
                        if profile == Profile::None {
                            let center =
                                egui::pos2(response.rect.left() + 26., response.rect.center().y);
                            p.circle_stroke(center, 10., Stroke::new(1.5, colors.ink));
                            p.line_segment(
                                [center + egui::vec2(-7., 7.), center + egui::vec2(7., -7.)],
                                Stroke::new(1.5, colors.ink),
                            );
                            p.text(
                                response.rect.center(),
                                Align2::CENTER_CENTER,
                                profile.label(),
                                FontId::proportional(text_size::SECONDARY),
                                colors.ink,
                            );
                        } else {
                            profile_icon(
                                &p,
                                Rect::from_min_max(
                                    response.rect.min + egui::vec2(12., 8.),
                                    egui::pos2(
                                        response.rect.right() - 12.,
                                        response.rect.top() + 76.,
                                    ),
                                ),
                                profile,
                                colors.ink,
                                ui.is_enabled(),
                            );
                            let mut label = egui::text::LayoutJob::simple(
                                profile.label().to_owned(),
                                FontId::proportional(text_size::SECONDARY),
                                colors.ink,
                                width - 4.,
                            );
                            label.halign = egui::Align::Center;
                            let galley = ui.fonts_mut(|fonts| fonts.layout_job(label));
                            p.galley(
                                egui::pos2(
                                    response.rect.center().x,
                                    response.rect.top() + 82.,
                                ),
                                galley,
                                colors.ink,
                            );
                        }
                        if *current == profile {
                            let y = if profile == Profile::None {
                                response.rect.center().y
                            } else {
                                response.rect.top() + 13.
                            };
                            let center = egui::pos2(response.rect.right() - 14., y);
                            p.add(egui::Shape::line(
                                vec![center + egui::vec2(-4., 0.), center + egui::vec2(-1., 3.), center + egui::vec2(5., -4.)],
                                Stroke::new(1.6, colors.ink),
                            ));
                        }
                        if response.has_focus() {
                            p.rect_stroke(
                                response.rect.shrink(2.),
                                4,
                                Stroke::new(1.5, colors.ink),
                                egui::StrokeKind::Inside,
                            );
                        }
                    }
                    responses.push((profile, response));
                }
            });
        }
    });
    if ui.is_enabled()
        && let Some(index) = responses.iter().position(|(_, r)| r.has_focus())
    {
        let step = ui.input(|i| {
            if i.key_pressed(Key::ArrowRight) {
                1
            } else if i.key_pressed(Key::ArrowLeft) {
                -1
            } else if i.key_pressed(Key::ArrowDown) {
                columns as isize
            } else if i.key_pressed(Key::ArrowUp) {
                -(columns as isize)
            } else {
                0
            }
        });
        if step != 0 {
            let next = if index == 0 && step == columns as isize {
                1
            } else if index <= columns && step == -(columns as isize) {
                0
            } else {
                (index as isize + step).clamp(0, responses.len() as isize - 1) as usize
            };
            *current = responses[next].0;
            interaction.activated = true;
            responses[next].1.request_focus();
        }
    }
    interaction
}

fn profile_boundary(profile: Profile) -> Vec<egui::Vec2> {
    let v = egui::vec2;
    let quarter = |radius: f32, origin: egui::Vec2, convex: bool| {
        (0..=16).map(move |i| {
            let angle = std::f32::consts::FRAC_PI_2 * i as f32 / 16.;
            origin
                + radius
                    * if convex {
                        v(1. - angle.cos(), 1. - angle.sin())
                    } else {
                        v(angle.sin(), angle.cos())
                    }
        })
    };
    match profile {
        Profile::None => vec![v(0., 0.)],
        Profile::Library => vec![v(0.,1.),v(0.25,0.),v(0.4,0.),v(0.4,0.7),v(0.8,0.7),v(0.8,0.)],
        Profile::Chamfer => vec![v(0., 0.85), v(0.85, 0.)],
        Profile::Bevel => vec![v(0., 0.45), v(0.95, 0.)],
        Profile::Roundover => quarter(0.9, egui::Vec2::ZERO, true).collect(),
        Profile::Cove => quarter(0.9, egui::Vec2::ZERO, false).collect(),
        Profile::Rabbet => vec![v(0., 0.55), v(0.85, 0.55), v(0.85, 0.)],
        Profile::Groove => vec![
            v(0., 0.),
            v(0.3, 0.),
            v(0.3, 0.5),
            v(0.75, 0.5),
            v(0.75, 0.),
        ],
        Profile::Ogee => quarter(0.45, v(0., 0.45), true)
            .chain(quarter(0.45, v(0.45, 0.), false).skip(1))
            .collect(),
        Profile::Bead => std::iter::once(v(0., 1.05))
            .chain(quarter(0.75, v(0.2, 0.2), true))
            .chain(std::iter::once(v(1.05, 0.)))
            .collect(),
    }
}

pub(super) fn profile_tile_icon(p: &egui::Painter, rect: Rect, profile: Profile, ink: Color32) {
    let rect = rect.shrink(1.);
    let scale = rect.width() / 1.5;
    let mut edge = vec![rect.left_bottom()];
    edge.extend(profile_boundary(profile).into_iter().map(|v| rect.min + v * scale));
    edge.push(rect.right_top());
    p.add(egui::Shape::line(edge, Stroke::new(1.6, ink)));
    p.extend(egui::Shape::dashed_line(
        &[rect.left_bottom(), rect.right_bottom(), rect.right_top()],
        Stroke::new(1., ink),
        2.,
        2.,
    ));
}

/// Cross sections show the retained wood and highlighted cutting boundary.
/// Triangulate spans in one mesh so concave profiles fill without antialiased seams.
pub(super) fn profile_icon(
    p: &egui::Painter,
    rect: Rect,
    profile: Profile,
    ink: Color32,
    enabled: bool,
) {
    let v = egui::vec2;
    let boundary = profile_boundary(profile);
    let scale = rect.width().min(rect.height()) / 1.5;
    let span = (rect.width() / scale - 0.15).max(1.35);
    let origin = rect.center() - v(span / 2., 0.675) * scale;
    let at = |point: egui::Vec2| origin + point * scale;
    let wood = Color32::from_rgb(207, 165, 107).gamma_multiply(if enabled { 1. } else { 0.45 });
    let cut = if enabled {
        Color32::from_rgb(66, 140, 194)
    } else {
        ink
    };
    let mut path: Vec<_> = boundary.iter().copied().map(at).collect();
    let last = *boundary.last().unwrap();
    let final_span = [last, v(span, 0.)];
    let mut fill = egui::Mesh::default();
    for pair in boundary.windows(2).chain(std::iter::once(&final_span[..])) {
        if pair[1].x > pair[0].x {
            let base = fill.vertices.len() as u32;
            for point in [pair[0], pair[1], v(pair[1].x, 1.35), v(pair[0].x, 1.35)] {
                fill.colored_vertex(at(point), wood);
            }
            fill.add_triangle(base, base + 1, base + 2);
            fill.add_triangle(base, base + 2, base + 3);
        }
    }
    p.add(egui::Shape::mesh(fill));
    path.extend([at(v(span, 0.)), at(v(span, 1.35)), at(v(0., 1.35))]);
    p.add(egui::Shape::closed_line(path, Stroke::new(1.2, ink)));
    p.add(egui::Shape::line(
        vec![at(v(0., 1.1)), at(v(0., 0.)), at(v(1.1, 0.))],
        Stroke::new(1., ink.gamma_multiply(0.25)),
    ));
    p.add(egui::Shape::line(
        boundary.into_iter().map(at).collect(),
        Stroke::new(2.2, cut),
    ));
}

pub(super) fn profile_width_label(profile: Profile, surface: bool) -> &'static str {
    if surface {
        tr!("router.width")
    } else {
        match profile {
            Profile::Roundover | Profile::Cove | Profile::Bead => tr!("router.radius"),
            Profile::Ogee => tr!("router.size"),
            _ => tr!("router.width"),
        }
    }
}

fn profile_dimensions(ui: &mut egui::Ui, units: UnitSettings, settings: &mut Settings, surface: bool) {
    use crate::inspector_table::inspector_field;
    if settings.profile == Profile::None {
        return;
    }
    let width = profile_width_label(settings.profile, surface);
    size_field(ui, units, "width", width, &mut settings.width);
    if surface
        && !matches!(
            settings.profile,
            Profile::Bevel | Profile::Groove | Profile::Rabbet
        )
    {
        size_field(ui, units, "depth", tr!("router.depth"), &mut settings.depth);
    }
    match settings.profile {
        Profile::Bevel => {
            inspector_field(ui, "angle", tr!("router.angle"), |ui| {
                ui.add(angle_input(&mut settings.angle_degrees, units))
            });
        }
        Profile::Rabbet | Profile::Groove => {
            size_field(ui, units, "depth", tr!("router.depth"), &mut settings.depth);
            if settings.profile == Profile::Groove && !surface {
                size_field(ui, units, "offset", tr!("router.offset"), &mut settings.offset);
            }
        }
        Profile::Bead => {
            size_field(ui, units, "shoulder", tr!("router.shoulder"), &mut settings.offset);
        }
        _ => {}
    }
    if !surface
        && matches!(
            settings.profile,
            Profile::Bevel | Profile::Rabbet | Profile::Groove
        )
    {
        ui.control_checkbox(&mut settings.reverse, tr!("router.reverse"));
    }
}

enum BrushInput<'a> {
    Distance(&'a mut f64),
    Angle(&'a mut f64),
    Toggle(&'a mut bool),
}

fn brush_inputs(settings: &mut Settings) -> Vec<(&'static str, BrushInput<'_>)> {
    let profile = settings.profile;
    let mut inputs = vec![(
        profile_width_label(profile, false),
        BrushInput::Distance(&mut settings.width),
    )];
    // The brush can target both a corner and a drawn surface path. Surface
    // paths use an explicit depth except for bevels, which derive it from angle.
    if profile != Profile::Bevel {
        inputs.push((tr!("router.depth"), BrushInput::Distance(&mut settings.depth)));
    }
    match profile {
        Profile::Bevel => inputs.push((
            tr!("router.angle"),
            BrushInput::Angle(&mut settings.angle_degrees),
        )),
        Profile::Groove => inputs.push((
            tr!("router.offset"),
            BrushInput::Distance(&mut settings.offset),
        )),
        Profile::Bead => inputs.push((
            tr!("router.shoulder"),
            BrushInput::Distance(&mut settings.offset),
        )),
        _ => {}
    }
    if matches!(profile, Profile::Bevel | Profile::Rabbet | Profile::Groove) {
        inputs.push((
            tr!("router.reverse"),
            BrushInput::Toggle(&mut settings.reverse),
        ));
    }
    inputs
}

fn brush_input(
    units: UnitSettings,
    ui: &mut egui::Ui,
    rect: Rect,
    id: (u8, usize),
    label: &str,
    input: BrushInput<'_>,
    interactive: bool,
) {
    let clip = ui.clip_rect().intersect(rect);
    if !clip.is_positive() {
        return;
    }
    let enabled = interactive && ui.clip_rect().contains_rect(rect);
    let mut builder = egui::UiBuilder::new().id_salt(id);
    if !enabled {
        builder = builder.disabled();
    }
    let input = match input {
        BrushInput::Distance(value) => size_input(value, units),
        BrushInput::Angle(value) => angle_input(value, units),
        BrushInput::Toggle(value) => {
            let mut cell = ui.new_child(
                builder.max_rect(rect).layout(egui::Layout::centered_and_justified(
                    egui::Direction::LeftToRight,
                )),
            );
            cell.set_clip_rect(clip);
            let response = cell
                .add(
                    egui::Button::new(RichText::new(label).size(text_size::SMALL))
                        .selected(*value)
                        .wrap(),
                )
                .on_hover_text(label);
            if response.clicked() {
                *value = !*value;
            }
            return;
        }
    };
    number_cell(ui, builder, rect, label, input);
}

const FIELD_HEIGHT: f32 = 42.;

pub(super) fn inspector_number(ui: &mut egui::Ui, key: &str, label: &str, input: egui::DragValue<'_>) {
    let (_, rect) = ui.allocate_space(egui::vec2(ui.available_width(), FIELD_HEIGHT));
    number_cell(ui, egui::UiBuilder::new().id_salt(key), rect, label, input);
}

fn number_cell(
    ui: &mut egui::Ui,
    builder: egui::UiBuilder,
    rect: Rect,
    label: &str,
    input: egui::DragValue<'_>,
) {
    let clip = ui.clip_rect().intersect(rect);
    let colors = ControlPalette::for_ui(ui);
    let background = ui.painter().add(egui::Shape::Noop);
    let mut cell = ui.new_child(
        builder
            .max_rect(rect.shrink2(egui::vec2(5., 2.)))
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    cell.set_clip_rect(clip);
    cell.spacing_mut().item_spacing.y = 0.;
    cell.visuals_mut().button_frame = false;
    cell.add(egui::Label::new(RichText::new(label).weak().size(text_size::SMALL)).truncate());
    let response = cell
        .add_sized([cell.available_width(), cell.available_height()], input)
        .accessible_name(label);
    let (fill, outline) = colors.choice(response.widget_state(), false);
    ui.painter().set(background, egui::Shape::rect_filled(rect, 8, fill));
    ui.painter().rect_stroke(rect, 8, outline, egui::StrokeKind::Inside);
}

pub(super) fn shaping_options_layer_id() -> egui::LayerId {
    egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("shaping/tool-options"))
}

impl BenchUpApp {
    pub(super) fn shaping_tool_active(&self) -> bool {
        self.drilling() || self.shaping_brush_profile().is_some()
    }

    pub(super) fn shaping_options_bar(
        &mut self,
        ui: &egui::Ui,
        viewport: Rect,
        rail: Option<Rect>,
        view_bar: Rect,
    ) -> Option<Rect> {
        use viewports::{TOOL_PANEL_GAP as GAP, TOOL_PANEL_INSET as INSET};
        const MIN_FIELD_WIDTH: f32 = 100.;

        let layer = shaping_options_layer_id();
        let drill = self.drilling();
        let visible = self.shaping_tool_active() && self.history_preview.is_none();
        let progress = ui.ctx().animate_bool(layer.id.with("slide"), visible);
        let previous = self.router_editor.duplicate.clone().unwrap_or_else(|| self.router.settings.clone());
        let profile = previous.profile;
        if progress <= 0. || (!drill && matches!(profile, Profile::None | Profile::Library)) {
            return None;
        }
        let width = viewports::tool_panel_width(viewport)?;
        let inner_width = width - 2. * INSET;
        let colors = Palette::for_ui(ui);
        let title = ui.painter().layout(
            if drill && self.router.grid.dynamic {
                let grid = self.router.grid;
                format!("{} · {} × {}", tr!("drill.tool"), grid.columns.count, grid.rows.count)
            } else if drill {
                tr!("drill.tool").into()
            } else {
                profile.label().into()
            },
            semibold(text_size::BODY),
            colors.ink,
            inner_width - 22.,
        );
        let header_height = title.size().y.max(20.);
        let mut settings = previous.clone();
        let mut diameter = self.router.diameter;
        let mut depth = self.router.drill_depth;
        let mut through = self.router.through;
        let inputs = if drill {
            let mut fields = vec![(tr!("joinery.diameter"), BrushInput::Distance(&mut diameter))];
            if !through {
                fields.push((tr!("router.depth"), BrushInput::Distance(&mut depth)));
            }
            fields.push((tr!("drill.through"), BrushInput::Toggle(&mut through)));
            fields
        } else {
            brush_inputs(&mut settings)
        };
        let columns = (((inner_width + GAP) / (MIN_FIELD_WIDTH + GAP)) as usize)
            .clamp(1, inputs.len());
        let rows = inputs.len().div_ceil(columns);
        let height = 2. * INSET + header_height + rows as f32 * (FIELD_HEIGHT + GAP);
        let rect = self.tool_panel_rect(viewport, rail, view_bar, egui::vec2(width, height))?;
        let interactive = self.tool_panel_interactive(ui, visible);
        let revealed = viewports::sliding_tool_panel(
            ui,
            layer,
            viewport,
            rect,
            progress,
            interactive,
            |ui, interior| {
                let top = interior.min;
                let icon = Rect::from_center_size(
                    top + egui::vec2(8., header_height * 0.5),
                    Vec2::splat(16.),
                );
                if drill {
                    drill::drill_icon(ui.painter(), icon, colors.ink);
                } else {
                    profile_tile_icon(ui.painter(), icon, profile, colors.ink);
                }
                ui.painter().galley(
                    top + egui::vec2(22., (header_height - title.size().y) * 0.5),
                    title,
                    colors.ink,
                );
                let field_width = (inner_width - (columns - 1) as f32 * GAP) / columns as f32;
                for (index, (label, input)) in inputs.into_iter().enumerate() {
                    let cell = Rect::from_min_size(
                        top + egui::vec2(
                            (index % columns) as f32 * (field_width + GAP),
                            header_height + GAP + (index / columns) as f32 * (FIELD_HEIGHT + GAP),
                        ),
                        egui::vec2(field_width, FIELD_HEIGHT),
                    );
                    brush_input(self.doc.display.units, ui, cell, (if drill { u8::MAX } else { profile as u8 }, index), label, input, interactive);
                }
            },
        );
        if drill && interactive {
            self.router.diameter = diameter;
            self.router.drill_depth = depth;
            self.router.through = through;
        } else if interactive && settings != previous {
            if let Some(duplicate) = &mut self.router_editor.duplicate {
                *duplicate = settings;
            } else {
                self.router.remember_brush(settings);
            }
        }
        Some(revealed)
    }

    pub(super) fn selected_route_at(&mut self, pos: Pos2) -> Option<u64> {
        if !self
            .selected
            .iter()
            .any(|id| self.doc.model.routes.contains_key(id))
        {
            return None;
        }
        let edge = self.router_edge_at(pos)?;
        (self.selected.contains(&edge) && self.doc.model.routes.contains_key(&edge)).then_some(edge)
    }

    pub(super) fn add_route_selection(
        &self,
        mesh: &mut renderer::Mesh,
        camera: &Camera,
        model: &Model,
        selected_color: Color32,
        hover_color: Color32,
    ) {
        if self.history_preview.is_some() {
            return;
        }
        for id in self
            .selected
            .iter()
            .copied()
            .chain(self.hover.filter(|id| !self.selected.contains(id)))
        {
            if let Some(control) = model.routing_appearance.edge_controls.get(&id)
                && !control.hidden
                && control.parent.is_none_or(|parent| !model.is_hidden(parent))
            {
                let color = if self.selected.contains(&id) {
                    selected_color
                } else {
                    hover_color
                };
                mesh.set_entity(Some(id));
                mesh.world_line(camera, control.points[0], control.points[1], 3., color);
                mesh.set_entity(None);
            }
        }
    }

    pub(super) fn close_router(&mut self) {
        if self.tool == Tool::Router {
            self.set_tool(Tool::Select);
        }
        self.router_editor = Default::default();
    }

    pub(super) fn router_edge_at(&mut self, pos: Pos2) -> Option<u64> {
        self.prepare_picking();
        let model = &self.doc.model;
        let (edge, _) = self.picking_cache.pick_edge(
            model,
            &self.face_cache,
            &self.entity_cache,
            &self.doc.camera,
            dv(self.viewport.size()),
            dv(pos - self.viewport.min),
            8.,
        )?;
        Target::for_edge(model, edge)?;
        model.entity_in_context(edge)?;
        (!model.is_hidden(edge) && !self.design_machining_geometry(edge)).then_some(edge)
    }

    pub(super) fn shaped_edge_at(&mut self, pos: Pos2) -> Option<u64> {
        if self.history_preview.is_some() {
            return None;
        }
        self.router_edge_at(pos)
            .filter(|edge| self.doc.model.routes.contains_key(edge))
    }

    pub(super) fn clean_shaping_click(&mut self, pos: Pos2, ctx: &egui::Context) {
        if let Some(id) = self.drill_at(pos) {
            self.modify_drill(id, None, ctx);
            return;
        }
        if let Some(edge) = self.shaped_edge_at(pos)
            && self.apply_shaping_profile(BTreeSet::from([edge]), ctx, |settings| {
                settings.profile = Profile::None;
            })
        {
            self.hover = None;
        }
    }

    pub(super) fn shaping_brush_profile(&self) -> Option<Profile> {
        let profile = self.router.settings.profile;
        (self.main_section == MainSection::Shaping
            && self.tool == Tool::Router
            && !self.router.drill
            && self.router.brush
            && (SHAPING_PROFILES.contains(&profile) || profile == Profile::Library))
            .then_some(profile)
    }

    pub(super) fn arm_shaping_brush(&mut self, profile: Profile) {
        self.set_tool(Tool::Router);
        self.router_editor.duplicate = None;
        self.router.brush = true;
        self.router.select_profile(profile);
    }

    fn arm_shaping_settings(&mut self, settings: Settings) {
        self.arm_shaping_brush(settings.profile);
        self.router.settings = settings;
    }

    fn duplicate_shaping_profile(&mut self, settings: Settings, ctx: &egui::Context) {
        self.arm_shaping_brush(settings.profile);
        if settings.bit.is_some() { self.router.settings = settings.clone(); }
        self.router_editor.duplicate = Some(settings);
        self.say(ctx, tr!("shaping.place_duplicate"));
    }

    pub(super) fn shaping_viewport_menu(&mut self, ui: &mut egui::Ui) {
        if let Some(id) = self.context_position.and_then(|point| self.drill_at(point)) {
            if let Some(remove) = drill::menu(ui) {
                self.drill_action(id, remove, ui.ctx());
            }
            return;
        }
        let edge = self
            .context_position
            .and_then(|point| self.router_edge_at(point));
        if let Some(edge) = edge {
            let edges = BTreeSet::from([edge]);
            if let Some(action) = self.shaping_edge_menu(ui, &edges) {
                self.apply_shaping_menu_action(edges, action, ui.ctx());
            }
            return;
        }
        Self::configure_entity_menu(ui);
        if let Some(profile) = shaping_profile_menu(ui, self.shaping_brush_profile()) {
            self.arm_shaping_brush(profile);
            ui.close();
        }
    }

    pub(super) fn shaping_edge_menu(&self, ui: &mut egui::Ui, edges: &BTreeSet<u64>) -> Option<ShapingMenuAction> {
        Self::configure_entity_menu(ui);
        let edge = *edges.first()?;
        let board = Target::for_edge(&self.doc.model, edge)?;
        let current = self.doc.model.routes.get(&edge).map(|settings| settings.profile);
        let has_route = edges.iter().any(|edge| self.doc.model.routes.contains_key(edge));
        let editable = self.route_edges_editable(ui.ctx(), board, edges);
        let can_inspect = self.history_preview.is_none()
            && !self.project.blocked()
            && !board.protected(&self.doc.model, edges);
        let action = if has_route && ui.add_enabled(
            can_inspect, Self::menu_item_button(ui, tr!("router.edit"), Some("router")),
        ).menu_activated() {
            Some(ShapingMenuAction::Edit)
        } else if let Some(profile) = ui.add_enabled_ui(editable, |ui| shaping_profile_menu(ui, current)).inner {
            Some(ShapingMenuAction::SetProfile(profile))
        } else if has_route && ui.add_enabled(
            editable, Self::menu_item_button(ui, tr!("router.removed"), Some("delete")),
        ).menu_activated() {
            Some(ShapingMenuAction::SetProfile(Profile::None))
        } else {
            None
        };
        if action.is_some() {
            ui.close();
        }
        action
    }

    pub(super) fn apply_shaping_menu_action(
        &mut self,
        edges: BTreeSet<u64>,
        action: ShapingMenuAction,
        ctx: &egui::Context,
    ) {
        match action {
            ShapingMenuAction::Edit => {
                let Some(&edge) = edges.first() else { return; };
                let parent = self.doc.model.parent(edge);
                if self.doc.model.edit_context != parent {
                    self.navigate_context(parent, ctx);
                } else {
                    self.set_tool(Tool::Select);
                }
                self.inspect_router_edges(edges, ctx);
            }
            ShapingMenuAction::SetProfile(profile) => {
                self.apply_shaping_profile(edges, ctx, |settings| settings.profile = profile);
            }
        }
        self.context_position = None;
    }

    fn apply_shaping_profile(
        &mut self,
        edges: BTreeSet<u64>,
        ctx: &egui::Context,
        mut update: impl FnMut(&mut Settings),
    ) -> bool {
        let Some(board) = edges
            .first()
            .and_then(|edge| Target::for_edge(&self.doc.model, *edge))
        else {
            return false;
        };
        // Use a temporary draft so applying a profile leaves the inspected edges alone.
        let inspected = std::mem::take(&mut self.router_editor);
        self.load_route_edges(board, edges);
        for settings in self.router_editor.draft.values_mut() {
            update(settings);
            if settings.profile != Profile::Library { settings.bit = None; }
        }
        let applied = self.apply_router_profile(ctx);
        self.router_editor = inspected;
        applied
    }

    pub(super) fn router_click(&mut self, pos: Pos2, ctx: &egui::Context) {
        let brush = self.shaping_brush_profile();
        let duplicate = brush.and(self.router_editor.duplicate.clone());
        let Some(edge) = self.router_edge_at(pos) else {
            self.say(
                ctx,
                if duplicate.is_some() {
                    tr!("shaping.place_duplicate")
                } else if brush.is_some() {
                    tr!("shaping.apply_profile")
                } else {
                    Tool::Router.instructions()
                },
            );
            return;
        };
        if brush.is_some() {
            let brush_settings = duplicate.clone().unwrap_or_else(|| self.router.settings.clone());
            let applied = self.apply_shaping_profile(BTreeSet::from([edge]), ctx, |settings| {
                *settings = brush_settings.clone();
            });
            if applied && duplicate.is_some() {
                self.router_editor.duplicate = None;
                self.notice = None;
            }
            return;
        }
        if self.doc.model.parent(edge) != self.doc.model.edit_context {
            if !self.part_edit_mode_available() {
                return;
            }
            if self.doc.model.is_locked(edge) {
                self.say(ctx, tr!("app.unlock_the_object_before_opening_it"));
                return;
            }
            // Open each enclosing assembly down to the edge's own group.
            while let Some(owner) = self.doc.model.entity_in_context(edge) {
                if owner == edge {
                    break;
                }
                if !self.doc.model.enter_object(owner) {
                    return;
                }
            }
            self.outliner_anchor = None;
            self.selected.clear();
            self.hover = None;
            self.notice = None;
        }
        // Switching tools clears the transient router editor. Rebuild it after
        // the switch so the Router section shows the clicked edge's profile.
        self.set_tool(Tool::Select);
        self.inspect_router_edge(edge, ctx);
    }

    fn load_route_edges(&mut self, board: Target, edges: BTreeSet<u64>) {
        let model = &self.doc.model;
        let original: BTreeMap<_, _> = edges
            .into_iter()
            .filter(|id| Target::for_edge(model, *id) == Some(board))
            .map(|id| (id, model.routes.get(&id).cloned()))
            .collect();
        let draft = original
            .iter()
            .map(|(&id, settings)| {
                (
                    id,
                    settings.clone().unwrap_or(Settings {
                        bit: None,
                        profile: Profile::None,
                        ..self.router.settings
                    }),
                )
            })
            .collect();
        self.router_editor = Editor {
            drill: None,
            last_drill_target: None,
            adjusting_drill: false,
            active: self.router_editor.active,
            reveal: self.router_editor.reveal,
            scroll_to: self.router_editor.scroll_to,
            duplicate: self.router_editor.duplicate.clone(),
            selection: self.selected.clone(),
            board: Some(board),
            scope: model.edit_context,
            rims: None,
            section: None,
            surface: original.keys().any(|id| model.route_on_surface(*id)),
            surface_revision: None,
            original,
            draft,
            validation: None,
        };
    }

    fn route_lease_targets(&self, board: Target, edges: &BTreeSet<u64>) -> Option<BTreeSet<u64>> {
        let model = &self.doc.model;
        edges
            .iter()
            .map(|id| {
                (Target::for_edge(model, *id) == Some(board) && !model.is_hidden(*id))
                    .then(|| model.entity_in_context(*id))
                    .flatten()
            })
            .collect()
    }

    fn route_edges_editable(
        &self,
        ctx: &egui::Context,
        board: Target,
        edges: &BTreeSet<u64>,
    ) -> bool {
        !self.project.blocked()
            && self.history_preview.is_none()
            && self.shared_edit_allowed(ctx)
            && !board.protected(&self.doc.model, edges)
            && self
                .route_lease_targets(board, edges)
                .is_some_and(|targets| self.shared_fastener_edit_allowed(ctx, &targets))
    }

    fn validate_router_draft(&mut self, ctx: &egui::Context) {
        if self.router_editor.draft.is_empty() {
            self.router_editor.validation = None;
            return;
        }
        let revision = self.document_revision(ctx);
        let scope = self.main_section.joinery_scope(&self.doc.model);
        let stamp = (revision, self.doc.model.edit_context, scope);
        let editor = &mut self.router_editor;
        if editor
            .validation
            .as_ref()
            .is_some_and(|preview| preview.source == stamp && preview.draft == editor.draft)
        {
            return;
        }
        let mut source = self.doc.model.clone();
        apply_draft(&mut source, &editor.draft);
        editor.validation = Some(Validation {
            source: stamp,
            draft: editor.draft.clone(),
            result: self.joinery_geometry.evaluate_route_draft(&source, scope),
            candidate: source,
        });
    }

    /// Reveal Router on tool activation or when the Router tool inspects an edge. Disclosure
    /// state is then owned by the shared, immediately persisted preferences.
    pub(super) fn reveal_router_section(&mut self, ctx: &egui::Context) {
        if !std::mem::take(&mut self.router_editor.reveal) {
            return;
        }
        self.inspector = true;
        self.router_editor.active = true;
        self.fasteners.open = false;
        let key = if self.main_section == MainSection::Shaping {
            sidebar::DockSection::key(shaping_stage::ShapingSection::Editor)
        } else {
            "router"
        };
        sidebar::set_section_open(ctx, key, true);
        self.router_editor.scroll_to = true;
        ctx.request_repaint();
    }

    pub(super) fn inspect_router_edge(&mut self, edge: u64, ctx: &egui::Context) {
        self.inspect_router_edges(BTreeSet::from([edge]), ctx);
    }

    pub(super) fn inspect_router_edges(&mut self, edges: BTreeSet<u64>, ctx: &egui::Context) {
        let Some(board) = edges
            .first()
            .and_then(|edge| Target::for_edge(&self.doc.model, *edge))
        else {
            return;
        };
        if let Some(targets) = self.route_lease_targets(board, &edges) {
            self.selected = targets;
        }
        self.load_route_edges(board, edges);
        self.router_editor.reveal = true;
        self.reveal_router_section(ctx);
    }

    fn selected_route_edges(&self) -> BTreeSet<u64> {
        let model = &self.doc.model;
        let target = model.edit_context.map_or(Target::Loose, Target::Object);
        self.selected
            .iter()
            .copied()
            .filter(|&edge| Target::for_edge(model, edge) == Some(target))
            .collect()
    }

    pub(super) fn router_selection_click(&mut self, pos: Pos2, hit: u64) {
        let edges = self.selected_route_edges();
        if !edges.is_empty() {
            let board = self.doc.model.edit_context.map_or(Target::Loose, Target::Object);
            self.load_route_edges(board, edges);
            return;
        }
        // Selection still resolves grouped geometry to its normal selectable
        // owner. Keep the actual clicked edge only in the transient editor.
        let edge = if self.doc.model.edges.contains_key(&hit) {
            Some(hit)
        } else if self.doc.model.objects.contains_key(&hit) {
            self.router_edge_at(pos)
        } else {
            None
        };
        if let Some(edge) = edge
            && self
                .doc
                .model
                .entity_in_context(edge)
                .is_some_and(|id| self.selected.contains(&id))
        {
            let board = Target::for_edge(&self.doc.model, edge).unwrap();
            self.load_route_edges(board, BTreeSet::from([edge]));
        } else if self.main_section == MainSection::Shaping
            && self.selected.contains(&hit)
            && let Some(group) = self.doc.model.objects.get(&hit)
            && let Some(settings) = group.entities.iter().find_map(|id| {
                self.doc
                    .model
                    .routes
                    .get(id)
                    .filter(|_| !self.doc.model.is_hidden(*id))
            })
        {
            let edges = group
                .entities
                .iter()
                .filter(|id| {
                    self.doc.model.routes.get(*id) == Some(settings)
                        && !self.doc.model.is_hidden(**id)
                })
                .copied()
                .collect();
            self.load_route_edges(Target::Object(hit), edges);
        } else {
            self.router_editor = Default::default();
        }
    }

    fn shaping_rims(&mut self, ui: &mut egui::Ui, revision: u64, board: Target) {
        let Target::Object(id) = board else { return };
        if self
            .router_editor
            .rims
            .as_ref()
            .is_none_or(|(r, _)| *r != revision)
        {
            let model = &self.doc.model;
            let mut rims = [BTreeSet::new(), BTreeSet::new()];
            if let Ok(frame) = model.joinery_frame(id)
                && let Some((lo, hi)) = frame.bounds(model, id)
            {
                let axis = thickness_axis(hi - lo);
                for edge in model.objects[&id]
                    .entities
                    .iter()
                    .filter_map(|e| model.edges.get(e))
                {
                    if model.is_hidden(edge.id) || model.is_locked(edge.id) {
                        continue;
                    }
                    let ends =
                        [edge.a, edge.b].map(|v| frame.local(model.vertices[&v].position)[axis]);
                    for (i, plane) in [hi[axis], lo[axis]].into_iter().enumerate() {
                        if ends.iter().all(|v| (v - plane).abs() < 1e-7) {
                            rims[i].insert(edge.id);
                        }
                    }
                }
            }
            self.router_editor.rims = Some((revision, rims));
        }
        let (_, rims) = self.router_editor.rims.as_ref().unwrap();
        if rims.iter().all(BTreeSet::is_empty) {
            return;
        }
        let mut choice = None;
        ui.weak(tr!("sidebar.edges"));
        workshop_controls::group(ui, |ui| {
            for (i, label) in [
                tr!("shaping.upper"),
                tr!("shaping.lower"),
                tr!("shaping.both"),
            ]
            .into_iter()
            .enumerate()
            {
                let active = if i < 2 {
                    self.router_editor.draft.keys().eq(rims[i].iter())
                } else {
                    self.router_editor
                        .draft
                        .keys()
                        .copied()
                        .eq(rims[0].union(&rims[1]).copied())
                };
                if ui
                    .add_enabled(
                        i == 2 || !rims[i].is_empty(),
                        egui::Button::selectable(active, label),
                    )
                    .clicked()
                {
                    choice = Some(i);
                }
            }
        });
        if let Some(i) = choice {
            let ids = if i == 2 {
                rims[0].union(&rims[1]).copied().collect()
            } else {
                rims[i].clone()
            };
            if let Some(targets) = self.route_lease_targets(board, &ids) {
                self.selected = targets;
                self.load_route_edges(board, ids);
            }
        }
    }
    pub(super) fn shaping_is_duplicating(&self) -> bool {
        self.shaping_brush_profile().is_some() && self.router_editor.duplicate.is_some()
    }

    pub(super) fn remove_shaping_feature(&mut self, ctx: &egui::Context) {
        if let Some(id) = self.selected_drill() {
            self.modify_drill(id, None, ctx);
            return;
        }
        let Some((edge, _)) = self.shaping_feature() else {
            return;
        };
        let edges = if self.router_editor.draft.contains_key(&edge) {
            self.router_editor.draft.keys().copied().collect()
        } else {
            BTreeSet::from([edge])
        };
        self.apply_shaping_menu_action(edges, ShapingMenuAction::SetProfile(Profile::None), ctx);
    }

    pub(super) fn shaping_feature(&self) -> Option<(u64, Settings)> {
        if self.history_preview.is_some() {
            return None;
        }
        if self.router_editor.scope == self.doc.model.edit_context
            && self.router_editor.selection == self.selected
        {
            self.router_editor.draft.keys().find_map(|&edge| {
                self.doc
                    .model
                    .routes
                    .get(&edge)
                    .map(|settings| (edge, settings.clone()))
            })
        } else {
            self.selected.iter().find_map(|&edge| {
                self.doc
                    .model
                    .routes
                    .get(&edge)
                    .map(|settings| (edge, settings.clone()))
            })
        }
    }

    pub(super) fn shaping_feature_selected(&self, edges: &BTreeSet<u64>) -> bool {
        !self.selected.is_disjoint(edges)
            || self.router_editor.scope == self.doc.model.edit_context
                && self.router_editor.selection == self.selected
                && self
                    .router_editor
                    .draft
                    .keys()
                    .any(|edge| edges.contains(edge))
    }

    fn shaping_rim_section(
        &mut self,
        revision: u64,
        edge: u64,
        settings: Settings,
    ) -> Option<&RimSection> {
        if self
            .router_editor
            .section
            .as_ref()
            .is_none_or(|(rev, id, stored, _)| (*rev, *id, stored) != (revision, edge, &settings))
        {
            self.router_editor.section = Some((
                revision,
                edge,
                settings.clone(),
                rim_section(&self.doc.model, edge, settings),
            ));
        }
        self.router_editor.section.as_ref()?.3.as_ref()
    }

    pub(super) fn shaping_section_card(&mut self, ui: &egui::Ui, viewport: Rect, bar: Rect) {
        let Some((edge, settings)) = self.shaping_feature() else {
            return;
        };
        let units = self.doc.display.units;
        let title = shaping_feature_title(&settings, units);
        if viewport.right() - bar.right() >= 255. {
            let caption = self
                .doc
                .model
                .route_board(edge)
                .and_then(|id| self.doc.model.objects.get(&id))
                .map_or_else(|| title.clone(), |part| format!("{title} · {}", part.name));
            egui::Area::new(egui::Id::unique("shaping/current-feature"))
                .anchor(
                    Align2::RIGHT_TOP,
                    egui::vec2(
                        viewport.right() - ui.ctx().content_rect().right() - 8.,
                        bar.top() - ui.ctx().content_rect().top(),
                    ),
                )
                .order(egui::Order::Foreground)
                .interactable(false)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style())
                        .inner_margin(egui::Margin::symmetric(9, 4))
                        .corner_radius(8)
                        .show(ui, |ui| {
                            ui.set_max_width(220.);
                            ui.add(egui::Label::new(caption).truncate());
                        });
                });
        }
        if viewport.width() < 460. || viewport.height() < 410. {
            return;
        }
        let revision = self.document_revision(ui.ctx());
        let section = self.shaping_rim_section(revision, edge, settings.clone());
        let pos = egui::pos2(viewport.left() + 16., bar.bottom() + 12.);
        egui::Area::new(egui::Id::unique("shaping/profile-section"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .movable(false)
            .interactable(false)
            .show(ui.ctx(), |ui| {
                let colors = Palette::for_ui(ui);
                egui::Frame::popup(ui.style())
                    .corner_radius(12)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_width(216.);
                        ui.label(section_label(ui, tr!("shaping.section")));
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(216., 106.), Sense::hover());
                        if let Some(section) = section {
                            paint_rim_section(
                                units,
                                ui.painter(),
                                rect,
                                section,
                                ControlPalette::for_ui(ui),
                                Palette::for_ui(ui).green,
                            );
                        } else if settings.bit.is_some() {
                            library::section(ui,rect,&settings);
                        } else {
                            profile_icon(
                                ui.painter(),
                                Rect::from_center_size(rect.center(), egui::vec2(176., 62.)),
                                settings.profile,
                                colors.ink,
                                true,
                            );
                            ui.text_weak(title);
                        }
                    });
            });
    }
    fn profile_tiles(&mut self, ui: &mut egui::Ui, current: &mut Settings) -> bool {
        let mut interaction = ProfileInteraction::default();
        workshop_controls::tile_grid(
            ui,
            &SHAPING_PROFILES,
            Profile::label,
            |ui, profile, label, size| {
                let tile = workshop_controls::tile(
                    ui,
                    label,
                    current.profile == profile,
                    size,
                    |ui, rect, ink| {
                        profile_tile_icon(ui.painter(), rect, profile, ink);
                    },
                );
                if tile.clicked() {
                    current.profile = profile;
                    interaction.activated = true;
                }
            },
        );
        self.library_button(ui);
        let lib = &self.router.library;
        if !lib.saved.is_empty() {
            workshop_controls::group_heading(ui, tr!("bits.mine"), None);
            let active = lib.matching(current);
            let choices: Vec<_> = (0..lib.saved.len()).collect();
            workshop_controls::tile_grid(
                ui,
                &choices,
                |i| library::name(&lib.saved[i]),
                |ui, i, label, size| {
                    let tile = workshop_controls::thumbnail(
                        ui, label, active == Some(i), size, 28.,
                        |ui, rect| library::section(ui, rect, &lib.saved[i]),
                    );
                    if tile.clicked() {
                        *current = lib.saved[i].clone();
                        interaction.activated = true;
                    }
                },
            );
        }
        interaction.activated
    }

    pub(super) fn router_contents(&mut self, ui: &mut egui::Ui) {
        let shaping = self.main_section == MainSection::Shaping;
        if self.drilling() {
            self.library_button(ui);
            drill_grid::controls(&mut self.router.grid, ui, false, self.doc.display.units);
            return;
        }
        if let Some(id) = self.selected_drill() {
            if shaping {
                self.library_button(ui);
            }
            self.drill_inspector(id, ui);
            return;
        }
        self.router_editor.drill = None;
        if self.router_editor.scope != self.doc.model.edit_context
            || self.router_editor.selection != self.selected
        {
            self.router_editor = Editor {
                active: self.router_editor.active,
                scroll_to: self.router_editor.scroll_to,
                duplicate: self.router_editor.duplicate.clone(),
                ..Default::default()
            };
        }
        let selected_edge = self
            .selected
            .iter()
            .copied()
            .find(|id| self.doc.model.edges.contains_key(id));
        if self.router_editor.board.is_none()
            && let Some(edge) = selected_edge
        {
            let board = Target::for_edge(&self.doc.model, edge).unwrap();
            self.load_route_edges(board, self.selected.clone());
        }
        if self.selected.is_empty()
            || !self
                .router_editor
                .draft
                .keys()
                .any(|id| self.doc.model.edges.contains_key(id))
        {
            if shaping {
                let mut settings = self.router.settings.clone();
                if self.shaping_brush_profile().is_none() {
                    settings.profile = Profile::None;
                    settings.bit = None;
                }
                if self.profile_tiles(ui, &mut settings) {
                    self.arm_shaping_brush(settings.profile);
                    if settings.profile == Profile::Library {
                        self.router.settings = settings;
                    }
                }
                if self.shaping_brush_profile() == Some(Profile::Library) {
                    library::pass(ui, &mut self.router.settings);
                }
            }
            ui.text_weak(if self.router_editor.duplicate.is_some() {
                tr!("shaping.place_duplicate")
            } else if self.shaping_brush_profile().is_some() {
                tr!("shaping.apply_profile")
            } else if self.main_section == MainSection::Shaping {
                tr!("router.click_edges")
            } else {
                tr!("router.select_edges")
            });
            self.router_editor.validation = None;
            return;
        }
        let ctx = ui.ctx().clone();
        let scope = self.doc.model.edit_context;
        let board = self
            .router_editor
            .board
            .unwrap_or_else(|| scope.map_or(Target::Loose, Target::Object));
        if self.router_editor.board != Some(board) {
            self.load_route_edges(board, self.selected.clone());
        } else if self.router_editor.original.iter().any(|(id, original)| {
            Target::for_edge(&self.doc.model, *id) != Some(board)
                || self.doc.model.routes.get(id).cloned() != *original
        }) {
            self.load_route_edges(board, self.router_editor.draft.keys().copied().collect());
        }
        let revision = self.document_revision(&ctx);
        if self.router_editor.surface_revision != Some(revision) {
            self.router_editor.surface = self
                .router_editor
                .draft
                .keys()
                .any(|id| self.doc.model.route_on_surface(*id));
            self.router_editor.surface_revision = Some(revision);
        }
        let mut settings = self
            .router_editor
            .draft
            .values()
            .next()
            .cloned()
            .unwrap_or_else(|| self.router.settings.clone());
        let previous = settings.clone();
        let interaction = if shaping {
            if let Target::Object(id) = board
                && let Some(piece) = self.doc.model.objects.get(&id)
            {
                ui.text_weak(&piece.name);
            }
            ui.add_space(4.);
            ui.separator();
            ui.add_space(4.);
            ui.text_weak(tr!("shaping.type"));
            let interaction = ProfileInteraction {
                activated: self.profile_tiles(ui, &mut settings),
            };
            ui.add_space(6.);
            ui.separator();
            ui.add_space(4.);
            if settings.profile != Profile::None {
                ui.text_weak(settings.title());
            }
            interaction
        } else {
            ui.text_label(tr!("router.profile"));
            profile_grid(ui, &mut settings.profile)
        };
        if settings.profile != Profile::Library {
            settings.bit = None;
        }
        if settings.bit.is_some() {
            library::pass(ui, &mut settings);
            ui.control_checkbox(&mut settings.reverse, tr!("router.reverse"));
            if shaping && ui.button(tr!("bits.save")).clicked() {
                self.copy_cut_to_library(&settings);
            }
        } else if shaping
            && !self.router_editor.surface
            && matches!(
                settings.profile,
                Profile::Roundover | Profile::Cove | Profile::Chamfer
            )
        {
            let label = if settings.profile == Profile::Chamfer {
                tr!("router.width")
            } else {
                tr!("router.radius")
            };
            let flat = self.shaping_feature().and_then(|(edge, _)| {
                self.shaping_rim_section(revision, edge, settings.clone())
                    .map(RimSection::flat_left)
            });
            let compact = ui.available_width() < 175.;
            let units = self.doc.display.units;
            ui.horizontal(|ui| {
                let colors = ControlPalette::for_ui(ui);
                let spacing = ui.spacing().item_spacing.x;
                let width = ui.available_width();
                let show_flat = flat.filter(|_| !compact);
                let field_width = if show_flat.is_some() {
                    (width - spacing) * 0.5
                } else {
                    width
                };
                colors.dimension_frame(ui, 8, true, |ui| {
                    ui.set_width((field_width - 16.).max(1.));
                    ui.label(RichText::new(label).weak().size(text_size::SMALL));
                    ui.add(size_input(&mut settings.width, units))
                        .accessible_name(label)
                });
                if let Some(flat) = show_flat {
                    colors.dimension_frame(ui, 8, false, |ui| {
                        ui.set_width((field_width - 16.).max(1.));
                        ui.label(
                            RichText::new(tr!("shaping.flat_left"))
                                .weak()
                                .size(text_size::SMALL),
                        );
                        ui.label(units.format_workshop_length(flat))
                    });
                }
            });
            if compact && let Some(flat) = flat {
                ui.horizontal_wrapped(|ui| {
                    ui.weak(tr!("shaping.flat_left"));
                    ui.label(units.format_workshop_length(flat));
                });
            }
        } else {
            profile_dimensions(ui, self.doc.display.units, &mut settings, self.router_editor.surface);
        }
        if shaping {
            self.shaping_rims(ui, revision, board);
            ui.add_space(6.);
            ui.separator();
            ui.add_space(4.);
        }
        if interaction.activated || settings != previous {
            if self.shaping_brush_profile().is_none() {
                self.router.settings = settings.clone();
            }
            for draft in self.router_editor.draft.values_mut() {
                *draft = settings.clone();
            }
            self.apply_router_profile(&ctx);
        }
        if shaping {
            let edges = self.router_editor.draft.keys().copied().collect();
            let saved = self.shaping_feature().map(|(_, settings)| settings);
            let can_remove = saved.is_some() && self.route_edges_editable(&ctx, board, &edges);
            let can_duplicate =
                saved.is_some() && !self.project.blocked() && self.shared_edit_allowed(&ctx);
            let (duplicate, remove) = ui
                .horizontal(|ui| {
                    let width =
                        ((ui.available_width() - ui.spacing().item_spacing.x) * 0.5).max(1.);
                    let duplicate = ui
                        .add_enabled_ui(can_duplicate, |ui| {
                            ui.add_sized(
                                [width, 30.],
                                egui::Button::new(tr!("context_menu.duplicate")),
                            )
                        })
                        .inner
                        .clicked();
                    let remove = ui
                        .add_enabled_ui(can_remove, |ui| {
                            ui.add_sized([width, 30.], egui::Button::new(tr!("common.remove")))
                        })
                        .inner
                        .clicked();
                    (duplicate, remove)
                })
                .inner;
            if duplicate && let Some(settings) = saved {
                self.duplicate_shaping_profile(settings, &ctx);
            } else if remove {
                self.remove_shaping_feature(&ctx);
            }
        }
    }

    fn apply_router_profile(&mut self, ctx: &egui::Context) -> bool {
        let Some(board) = self.router_editor.board else {
            return false;
        };
        let edges: BTreeSet<_> = self.router_editor.draft.keys().copied().collect();
        if edges.is_empty() {
            return false;
        }
        if !self.route_edges_editable(ctx, board, &edges) {
            self.say(ctx, tr!("router.protected"));
            return false;
        }
        if self
            .router_editor
            .draft
            .values()
            .all(|settings| settings.profile == Profile::None)
        {
            return self.commit_route_draft(tr!("router.removed"), ctx);
        }
        let unchanged = self.router_editor.draft.iter()
            .all(|(id, settings)| self.doc.model.routes.get(id) == Some(settings));
        if !unchanged && !self.apply_checked_route(board, ctx) {
            return false;
        }
        // Clean should stay active for erasing, but choosing a replacement
        // on a selected edge arms that exact cut for the next click.
        if self.tool == Tool::Clean
            && let Some(settings) = self.router_editor.draft.values().next().cloned()
        {
            self.arm_shaping_settings(settings);
        }
        true
    }

    fn apply_checked_route(&mut self, board: Target, ctx: &egui::Context) -> bool {
        self.validate_router_draft(ctx);
        if let Some((id, error)) = self
            .router_editor
            .validation
            .as_ref()
            .unwrap()
            .result
            .errors
            .iter()
            .find(|(id, _)| Target::for_edge(&self.doc.model, *id) == Some(board))
        {
            self.say(ctx, tr!("router.edge_error", id = id, error = error));
            return false;
        }
        self.commit_route_draft(tr!("router.applied"), ctx)
    }

    // The caller checks the evaluated draft and editing permission before committing.
    fn commit_route_draft(&mut self, label: &str, ctx: &egui::Context) -> bool {
        let before = self.doc.model.clone();
        apply_draft(&mut self.doc.model, &self.router_editor.draft);
        if self.doc.model == before {
            return true;
        }
        if let Err(error) = self.doc.model.validate_routes() {
            self.doc.model = before;
            self.say(ctx, error);
            return false;
        }
        if !self.commit_changed_edit(label, before, ctx) {
            return false;
        }
        // A constraint or relation may have moved stock during commit. Reuse
        // the exact validated mesh only if the complete input still matches.
        if let Some(validation) = self.router_editor.validation.take()
            && validation.candidate == self.doc.model
        {
            self.joinery_geometry.update_geometry(
                &self.doc.model,
                validation.source.2,
                Some(validation.result),
            );
        }
        for (id, original) in &mut self.router_editor.original {
            *original = self.doc.model.routes.get(id).cloned();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt as _;

    fn label(shape: &egui::Shape, text: &str) -> Option<Pos2> {
        match shape {
            egui::Shape::Text(t) if t.galley.job.text == text => {
                Some(t.pos + t.galley.size() * 0.5)
            }
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|s| label(s, text)),
            _ => None,
        }
    }

    #[test]
    fn tool_tote_chamfers_meet_across_all_four_finger_joints() {
        let mut doc =
            crate::project_files::decode(include_bytes!("../../../assets/start/tool-tote.bup")).unwrap();
        let width = 0.0155;
        for edge in [125, 173, 229, 285] {
            doc.model.routes.insert(edge, Settings {
                width,
                ..Settings::default()
            });
        }
        let evaluated = doc.model.evaluate_joinery();
        assert!(evaluated.errors.is_empty(), "{:?}", evaluated.errors);
        let model = evaluated.model;
        model.validate().unwrap();
        for (end, x, x_sign) in [(133, 0.016, -1.), (186, 0.444, 1.)] {
            for (side, y, y_sign) in [(292, 0.016, -1.), (239, 0.204, 1.)] {
                for (dx, dy) in [(0.004_f64, 0.010_f64), (0.008, 0.008), (0.010, 0.004)] {
                    let point = DVec3::new(x + x_sign * dx, y + y_sign * dy, 0.124);
                    let height = [end, side].into_iter()
                        .flat_map(|board| &model.objects[&board].entities)
                        .filter_map(|id| model.faces.get(id))
                        .filter_map(|face| {
                            let plane = benchup_core::faces::plane(&model, &face.vertices)?;
                            if plane.normal.z.abs() < 1e-7 {
                                return None;
                            }
                            let z = point.z - (point - plane.origin).dot(plane.normal) / plane.normal.z;
                            model.face_contains(face, DVec3::new(point.x, point.y, z), true).then_some(z)
                        })
                        .max_by(f64::total_cmp)
                        .expect("the corner must have a top surface");
                    let expected = point.z - width + dx.max(dy);
                    assert!(
                        (height - expected).abs() < 1e-6,
                        "{point:?}: {height} != {expected}"
                    );
                }
            }
        }
    }

    #[test]
    fn shaping_section_measures_flat_between_opposing_profiles() {
        let mut model = Model::default();
        let corners = [DVec3::ZERO, DVec3::X, DVec3::X + DVec3::Y, DVec3::Y];
        for i in 0..4 {
            model.add_edge(corners[i], corners[(i + 1) % 4]).unwrap();
        }
        let face = *model.faces.keys().next().unwrap();
        let normal = benchup_core::faces::plane(&model, &model.faces[&face].vertices)
            .unwrap()
            .normal;
        model.push_pull(face, 0.025 / normal.z).unwrap();
        model
            .make_object(&model.root_entities(), false, "Top")
            .unwrap();
        let edge_at = |z| {
            model
                .edges
                .values()
                .find(|edge| {
                    let (a, b) = model.points(edge);
                    ((a + b) * 0.5).distance(DVec3::new(0.5, 0., z)) < 1e-8
                })
                .unwrap()
                .id
        };
        let (upper, lower) = (edge_at(0.025), edge_at(0.));
        let roundover = Settings {
            profile: Profile::Roundover,
            width: 0.006,
            ..Default::default()
        };
        let chamfer = Settings {
            profile: Profile::Chamfer,
            width: 0.003,
            ..Default::default()
        };
        model.routes.insert(upper, roundover.clone());
        model.routes.insert(lower, chamfer.clone());
        for (i, (edge, settings)) in [(upper, roundover.clone()), (lower, chamfer)]
            .into_iter()
            .enumerate()
        {
            let section = rim_section(&model, edge, settings).unwrap();
            assert_eq!(section.active, i);
            assert!((section.thickness - 0.025).abs() < 1e-8);
            assert!((section.flat_left() - 0.016).abs() < 1e-8);
        }
        model.routes.remove(&lower);
        assert!((rim_section(&model, upper, roundover).unwrap().flat_left() - 0.019).abs() < 1e-8);
    }

    #[test]
    fn shaping_duplicate_copies_dimensions_to_the_destination_only() {
        let ctx = egui::Context::default();
        let mut model = Model::default();
        let corners = [DVec3::ZERO, DVec3::X, DVec3::X + DVec3::Y, DVec3::Y];
        for i in 0..4 {
            model.add_edge(corners[i], corners[(i + 1) % 4]).unwrap();
        }
        let face = *model.faces.keys().next().unwrap();
        let normal = benchup_core::faces::plane(&model, &model.faces[&face].vertices)
            .unwrap()
            .normal;
        model.push_pull(face, 0.1 / normal.z).unwrap();
        model
            .make_object(&model.root_entities(), false, "Top")
            .unwrap();
        let edge_at = |point| {
            model
                .edges
                .values()
                .find(|edge| {
                    let (a, b) = model.points(edge);
                    ((a + b) * 0.5).distance(point) < 1e-8
                })
                .unwrap()
                .id
        };
        let source = edge_at(DVec3::new(0.5, 1., 0.1));
        let midpoint = DVec3::new(0.5, 0., 0.1);
        let destination = edge_at(midpoint);
        let settings = Settings {
            profile: Profile::Roundover,
            width: 0.009,
            depth: 0.006,
            offset: 0.004,
            reverse: true,
            ..Default::default()
        };
        let original = Settings {
            profile: Profile::Chamfer,
            width: 0.003,
            ..Default::default()
        };
        model.routes.insert(source, settings.clone());
        model.routes.insert(destination, original.clone());
        let mut app = BenchUpApp::with_document(
            Document {
                model,
                ..Default::default()
            },
            None,
            true,
        );
        app.main_section = MainSection::Shaping;
        app.viewport = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        app.doc.camera.target = DVec3::new(0.5, 0.5, 0.05);
        app.doc.camera.distance = 3.;
        app.inspect_router_edge(source, &ctx);
        let selection = app.selected.clone();
        app.duplicate_shaping_profile(settings.clone(), &ctx);
        assert!(app.shaping_is_duplicating());
        assert_eq!(app.doc.model.routes[&destination], original);
        let point = app.viewport.min + pv(app
            .doc
            .camera
            .project(midpoint, dv(app.viewport.size()))
            .unwrap());
        app.router_click(point, &ctx);
        assert!(!app.shaping_is_duplicating());
        assert_eq!(app.shaping_brush_profile(), Some(settings.profile));
        assert_eq!(app.selected, selection);
        assert_eq!(app.doc.model.edit_context, None);
        assert_eq!(app.doc.model.routes[&source], settings);
        assert_eq!(app.doc.model.routes[&destination], settings);
        assert!(app.doc.history.undo(&mut app.doc.model));
        assert_eq!(app.doc.model.routes[&destination], original);
    }

    #[test]
    fn router_click_opens_the_owning_group_and_returns_to_select_with_its_edge() {
        for depth in 0..=2 {
            for locked in [false, true] {
                let mut model = Model::default();
                model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
                for _ in 0..depth {
                    model
                        .make_object(&model.root_entities(), false, "Assembly")
                        .unwrap();
                }
                let edge = *model.edges.keys().next().unwrap();
                let owner = model.parent(edge);
                if locked && let Some(owner) = owner {
                    model.locked.insert(owner);
                }
                let stock = model.clone();
                let mut app = BenchUpApp::with_document(
                    Document {
                        model,
                        ..Default::default()
                    },
                    None,
                    true,
                );
                app.project.modified = false;
                app.set_tool(Tool::Router);
                app.viewport = Rect::from_min_size(Pos2::new(10., 20.), egui::vec2(800., 600.));
                app.doc.camera.target = DVec3::X * 0.5;
                let point = app.viewport.min
                    + pv(app
                        .doc
                        .camera
                        .project(DVec3::X * 0.5, dv(app.viewport.size()))
                        .unwrap());
                let ctx = egui::Context::default();
                app.router_click(app.viewport.min + egui::vec2(5., 5.), &ctx);
                assert_eq!(app.tool, Tool::Router, "a miss must keep Router active");
                assert!(app.selected.is_empty());
                app.router_click(point, &ctx);
                let blocked = locked && owner.is_some();
                let mut expected = stock;
                expected.edit_context = if blocked { None } else { owner };
                assert_eq!(app.doc.model, expected);
                assert_eq!(app.tool, if blocked { Tool::Router } else { Tool::Select });
                assert!(app.doc.history.is_empty());
                assert!(!app.project.modified);
                if blocked {
                    assert!(app.selected.is_empty());
                    assert!(app.router_editor.draft.is_empty());
                } else {
                    assert_eq!(app.selected, BTreeSet::from([edge]));
                    assert_eq!(app.router_editor.scope, owner);
                    assert!(app.router_editor.draft.contains_key(&edge));
                    assert!(app.inspector);
                    let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                        assert_eq!(
                            sidebar::restored_header_open(ui, "router", false),
                            Some(true)
                        );
                    });
                    // Clicking again inside the open group keeps its scope.
                    app.set_tool(Tool::Router);
                    app.router_click(point, &ctx);
                    assert_eq!(app.doc.model, expected);
                    assert_eq!(app.selected, BTreeSet::from([edge]));
                    assert_eq!(app.tool, Tool::Select);
                }
            }
        }
    }

    #[test]
    fn an_open_line_drawn_on_a_face_applies_a_surface_groove_only_on_activation() {
        for grouped in [false, true] {
            let mut model = Model::default();
            let corners = [DVec3::ZERO, DVec3::X, DVec3::X + DVec3::Y, DVec3::Y];
            for i in 0..4 {
                model.add_edge(corners[i], corners[(i + 1) % 4]).unwrap();
            }
            let face = *model.faces.keys().next().unwrap();
            let normal = benchup_core::faces::plane(&model, &model.faces[&face].vertices)
                .unwrap()
                .normal;
            model.push_pull(face, 0.1 / normal.z).unwrap();
            let group = grouped.then(|| {
                model
                    .make_object(&model.root_entities(), false, "Stock")
                    .unwrap()
            });
            model.edit_context = group;
            let face_count = model.faces.len();
            let edge = model
                .add_edge(DVec3::new(0.2, 0.5, 0.1), DVec3::new(0.8, 0.5, 0.1))
                .unwrap();
            assert_eq!(
                model.faces.len(),
                face_count,
                "an open path must not create a filled face"
            );
            model.edit_context = None;
            let mut app = BenchUpApp::with_document(
                Document {
                    model,
                    ..Default::default()
                },
                None,
                true,
            );
            let stock = app.doc.model.clone();
            let ctx = egui::Context::default();
            app.inspect_router_edge(edge, &ctx);
            assert!(app.router_editor.surface);
            let input = |events| egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(640., 1200.))),
                events,
                ..Default::default()
            };
            let _ = ctx.run_test_ui(input(vec![]), |ui| app.router_contents(ui));
            let output = ctx.run_test_ui(input(vec![]), |ui| app.router_contents(ui));
            let card = output
                .shapes
                .iter()
                .find_map(|s| label(&s.shape, Profile::Groove.label()))
                .unwrap();
            let _ = ctx.run_test_ui(input(vec![egui::Event::PointerMoved(card)]), |ui| {
                app.router_contents(ui)
            });
            assert!(
                app.router_editor.validation.is_none(),
                "hover must not evaluate a routing preview"
            );
            assert_eq!(app.doc.model, stock);
            assert!(app.doc.history.is_empty());
            for pressed in [true, false] {
                let _ = ctx.run_test_ui(
                    input(vec![
                        egui::Event::PointerMoved(card),
                        egui::Event::PointerButton {
                            pos: card,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ]),
                    |ui| app.router_contents(ui),
                );
            }
            assert_eq!(app.doc.model.routes[&edge].profile, Profile::Groove);
            assert_eq!(app.doc.model.vertices, stock.vertices);
            assert!(app.doc.model.evaluate_joinery().errors.is_empty());
            let output = ctx.run_test_ui(input(vec![]), |ui| app.router_contents(ui));
            assert!(
                output
                    .shapes
                    .iter()
                    .any(|s| label(&s.shape, tr!("router.depth")).is_some())
            );
            assert!(app.doc.history.undo(&mut app.doc.model));
            assert!(app.doc.model.routes.is_empty());
        }
    }

    #[test]
    fn ordinary_selection_updates_router_targets_without_revealing_the_inspector() {
        let mut model = Model::default();
        let edge = model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let doc = Document { model, ..Default::default() };
        let mut app = BenchUpApp::with_document(doc, None, true);
        app.inspector = false;
        app.selected.insert(edge);
        app.router_selection_click(Pos2::ZERO, edge);
        app.reveal_router_section(&egui::Context::default());
        assert!(app.router_editor.draft.contains_key(&edge));
        assert!(!app.inspector);
        assert!(!app.router_editor.scroll_to);
    }

    #[test]
    fn router_section_requires_an_edge_selection_even_with_router_tool_active() {
        for tool in [Tool::Select, Tool::Router] {
            let mut model = Model::default();
            let edge = model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
            model.add_edge(DVec3::X, DVec3::Y).unwrap();
            model.add_edge(DVec3::Y, DVec3::ZERO).unwrap();
            let face = *model.faces.keys().next().unwrap();
            let mut app = BenchUpApp::with_document(
                Document {
                    model,
                    ..Default::default()
                },
                None,
                true,
            );
            app.set_tool(tool);
            let ctx = egui::Context::default();
            let shows_profiles = |app: &mut BenchUpApp| {
                let output = ctx.run_test_ui(egui::RawInput::default(), |ui| app.router_contents(ui));
                output.shapes.iter().any(|s| label(&s.shape, Profile::Groove.label()).is_some())
            };
            assert!(!shows_profiles(&mut app));
            app.selected.insert(face);
            assert!(!shows_profiles(&mut app));
            app.selected = BTreeSet::from([edge]);
            assert!(shows_profiles(&mut app));
            app.selected.clear();
            assert!(!shows_profiles(&mut app));
            assert!(app.router_editor.validation.is_none());
            assert!(app.doc.history.is_empty());
        }
    }

    #[test]
    fn router_validates_without_editing_stock_and_commits_one_undo_step() {
        let mut model = Model::default();
        let corners = [DVec3::ZERO, DVec3::X, DVec3::X + DVec3::Y, DVec3::Y];
        for i in 0..4 {
            model.add_edge(corners[i], corners[(i + 1) % 4]).unwrap();
        }
        let face = *model.faces.keys().next().unwrap();
        model.push_pull(face, 0.04).unwrap();
        let board = model
            .make_object(&model.root_entities(), false, "Board")
            .unwrap();
        let edge = *model.edges.keys().next().unwrap();
        // Exercise the large-scene cache path with unrelated geometry.
        model.paste_entities(
            &crate::picking::tests::triangle_grid(1024),
            DVec3::splat(5.),
        );
        let source_volume = model.solid_volume(board).unwrap();
        assert!(model.enter_object(board));
        let doc = Document {
            model,
            ..Default::default()
        };
        let mut app = BenchUpApp::with_document(doc, None, true);
        assert!(app.doc.model.enter_object(board) || app.doc.model.edit_context == Some(board));
        app.selected.insert(edge);
        // Router selects the edge and opens its section before applying settings.
        app.set_tool(Tool::Select);
        let ctx = egui::Context::default();
        app.load_route_edges(Target::Object(board), BTreeSet::from([edge]));
        for settings in app.router_editor.draft.values_mut() {
            settings.profile = Profile::Chamfer;
        }
        app.validate_router_draft(&ctx);
        let mut preview = app
            .router_editor
            .validation
            .as_ref()
            .unwrap()
            .result
            .model
            .clone();
        preview.edit_context = None;
        assert!(preview.solid_volume(board).unwrap() < source_volume);
        assert!(app.doc.model.routes.is_empty());
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        let render = |app: &mut BenchUpApp| {
            let _ = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    ..Default::default()
                },
                |ui| app.paint_scene(ui, rect),
            );
            assert!(
                app.render_face_cache.iter().next().is_some()
                    || app.face_cache.iter().next().is_some()
            );
        };
        render(&mut app);
        let stock = app.doc.model.vertices.clone();
        let validated = app.router_editor.validation.as_ref().unwrap().result.model.clone();
        app.commit_route_draft(tr!("router.applied"), &ctx);
        assert_eq!(app.joinery_geometry.result.as_ref().unwrap().model, validated);
        assert!(app.doc.model.routes.contains_key(&edge));
        assert_eq!(app.doc.model.vertices, stock);
        render(&mut app);
        let machined = app.joinery_geometry.result.as_ref().unwrap();
        assert!(machined.errors.is_empty());
        assert!(!machined.model.edges.contains_key(&edge), "applying routing must update the open group immediately");
        assert!(!app.render_model.shared().routing_appearance.faces.is_empty());
        let mut reopened = BenchUpApp::with_document(app.doc.clone(), None, true);
        reopened.doc.model.edit_context = None;
        render(&mut reopened);
        let machined = reopened.joinery_geometry.result.as_ref().unwrap();
        assert!(machined.errors.is_empty());
        assert!(!machined.model.edges.contains_key(&edge));
        assert!(reopened.doc.model.enter_object(board));
        let saved = reopened.doc.model.clone();
        let history_position = reopened.doc.history.position();
        for tool in [Tool::Select, Tool::Router, Tool::Move, Tool::Select] {
            reopened.set_tool(tool);
            render(&mut reopened);
            let machined_in_scope = reopened.joinery_geometry.result.as_ref().unwrap();
            assert!(machined_in_scope.errors.is_empty());
            assert!(!machined_in_scope.model.edges.contains_key(&edge), "routing must stay visible inside its group with {tool:?}");
            let (pick_model, _, _, _) = reopened.joinery_geometry.evaluated_picking(
                &reopened.doc.model, JoineryScope::EditContext, &reopened.doc.display,
            );
            assert!(!pick_model.edges.contains_key(&edge), "picking must use the visible routed geometry");
            assert!(!pick_model.routing_appearance.faces.is_empty());
            assert_eq!(reopened.doc.model, saved);
            assert_eq!(reopened.doc.history.position(), history_position);
        }
        reopened.doc.model.edit_context = None;
        render(&mut reopened);
        assert!(!reopened.joinery_geometry.result.as_ref().unwrap().model.edges.contains_key(&edge));
        assert!(app.doc.history.undo(&mut app.doc.model));
        assert!(app.doc.model.routes.is_empty());
        render(&mut app);
        assert!(app.render_model.shared().edges.contains_key(&edge));
    }
}
