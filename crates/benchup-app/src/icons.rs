use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use benchup_core::Tool;
use crate::color_theme::{Appearance, ColorTheme};

// Tool buttons, flyouts, and cursors share the same theme palette.
const OUTLINE: Color32 = Color32::from_rgb(63, 70, 76);

#[derive(Clone, Copy)]
struct ToolPalette {
    outline: Color32,
    red: Color32,
    blue: Color32,
    gold: Color32,
    yellow: Color32,
    pink: Color32,
    pink_edge: Color32,
    face: Color32,
    metal: Color32,
    warm_face: Color32,
}

impl ToolPalette {
    fn for_painter(p: &egui::Painter) -> Self {
        let Appearance { theme, dark } = Appearance::of(p.ctx());
        if dark {
            Self {
                outline: match theme {
                    ColorTheme::Original => Color32::from_rgb(203, 214, 204),
                    _ => crate::theme::Palette::for_painter(p).ink,
                },
                red: Color32::from_rgb(246, 142, 125),
                blue: Color32::from_rgb(131, 185, 239),
                gold: Color32::from_rgb(230, 190, 104),
                yellow: Color32::from_rgb(122, 97, 31),
                pink: Color32::from_rgb(127, 65, 86),
                pink_edge: Color32::from_rgb(244, 169, 195),
                face: Color32::from_rgb(65, 82, 95),
                metal: Color32::from_rgb(90, 106, 113),
                warm_face: Color32::from_rgb(98, 76, 44),
            }
        } else {
            Self {
                outline: OUTLINE,
                red: Color32::from_rgb(198, 57, 49),
                blue: Color32::from_rgb(48, 111, 173),
                gold: Color32::from_rgb(153, 108, 21),
                yellow: Color32::from_rgb(249, 205, 74),
                pink: Color32::from_rgb(235, 144, 171),
                pink_edge: Color32::from_rgb(168, 65, 106),
                face: Color32::from_rgb(211, 225, 238),
                metal: Color32::from_rgb(226, 231, 233),
                warm_face: Color32::from_rgb(249, 219, 166),
            }
        }
    }
}

/// Font-independent indicator shared by toolbar dropdown buttons.
pub fn dropdown_chevron(p: &egui::Painter, center: Pos2, color: Color32) {
    let points = [
        egui::vec2(-3.5, -1.5),
        egui::vec2(0., 2.),
        egui::vec2(3.5, -1.5),
    ]
    .map(|offset| center + offset);
    p.add(egui::Shape::line(points.to_vec(), Stroke::new(1.2, color)));
}

/// The same stroke, pointing toward a submenu.
pub fn submenu_chevron(p: &egui::Painter, center: Pos2, color: Color32) {
    let points = [
        egui::vec2(-1.5, -3.5),
        egui::vec2(2., 0.),
        egui::vec2(-1.5, 3.5),
    ]
    .map(|offset| center + offset);
    p.add(egui::Shape::line(points.to_vec(), Stroke::new(1.2, color)));
}

/// A fixed pivot: center dot, target ring, and four axis ticks.
pub fn origin_atom(color: Color32) -> egui::Atom<'static> {
    egui::Atom::paint(egui::vec2(18., 18.), move |ui, args| {
        origin_target(ui.painter(), args.rect.center(), color);
    })
}

/// Shared target geometry for the orbit selector and focus cursor.
pub fn origin_target(painter: &egui::Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.3, color);
    painter.circle_stroke(center, 4.5, stroke);
    painter.circle_filled(center, 1.5, color);
    for direction in [egui::vec2(1., 0.), egui::vec2(-1., 0.), egui::vec2(0., 1.), egui::vec2(0., -1.)] {
        painter.line_segment([center + direction * 5., center + direction * 8.], stroke);
    }
}

pub fn dropdown_atom(color: Color32) -> egui::Atom<'static> {
    egui::Atom::paint(egui::vec2(8., 12.), move |ui, args| {
        dropdown_chevron(ui.painter(), args.rect.center(), color);
    })
}

/// Font-independent three-dot icon for section action menus.
pub fn ellipsis_atom(color: Color32) -> egui::Atom<'static> {
    egui::Atom::paint(egui::vec2(16., 12.), move |ui, args| {
        for x in [-5., 0., 5.] {
            ui.painter()
                .circle_filled(args.rect.center() + egui::vec2(x, 0.), 1.5, color);
        }
    })
}

pub fn tool(p: &egui::Painter, rect: Rect, tool: Tool) {
    if tool == Tool::Select && p.ctx().global_style().visuals.dark_mode {
        // A contrasting border keeps the cursor visible over light model faces too.
        select_arrow(p, rect, Stroke::new(4.5, OUTLINE));
        select_arrow(p, rect, Stroke::new(2.2, Color32::WHITE));
        return;
    }
    ui_tool(p, rect, tool);
}

fn select_arrow(p: &egui::Painter, rect: Rect, stroke: Stroke) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.36;
    let xy = |x: f32, y: f32| c + egui::vec2(x * r, y * r);
    p.add(egui::Shape::closed_line(
        vec![
            xy(-0.55, -0.95),
            xy(-0.45, 0.8),
            xy(0.02, 0.34),
            xy(0.43, 1.),
            xy(0.77, 0.8),
            xy(0.34, 0.12),
            xy(0.95, 0.02),
        ],
        stroke,
    ));
}

#[derive(Clone, Default)]
struct IconMeshCache {
    entries: Vec<(IconMeshKey, Vec<egui::epaint::Mesh>)>,
}

#[derive(Clone, PartialEq)]
enum IconKind {
    Tool(Tool),
    RailTool(Tool, Color32),
    Line(String, Color32),
    Logo,
    Face(Color32, Color32),
}

#[derive(Clone, PartialEq)]
struct IconMeshKey {
    kind: IconKind,
    size: egui::Vec2,
    appearance: Appearance,
    pixels_per_point: f32,
}

// Browser cursor export needs vector shapes, independent of the UI mesh cache.
#[derive(Debug, Clone, Copy)]
pub(crate) enum CursorGlyph {
    Tool(Tool),
    Interact,
}

pub(crate) fn interact_cursor(p: &egui::Painter, rect: Rect) {
    crate::stroke_icons::paint(p, rect, crate::stroke_icons::INTERACT, ToolPalette::for_painter(p).red);
}

pub(crate) fn tool_vectors(p: &egui::Painter, rect: Rect, tool: Tool) {
    paint_tool(p, rect, tool, ToolPalette::for_painter(p));
}

pub fn ui_tool(p: &egui::Painter, rect: Rect, tool: Tool) {
    cached_icon(p, rect, IconKind::Tool(tool), |p, rect| {
        tool_vectors(p, rect, tool);
    });
}

pub fn rail_tool(p: &egui::Painter, rect: Rect, tool: Tool, ink: Color32) {
    cached_icon(p, rect, IconKind::RailTool(tool, ink), |p, rect| {
        match crate::stroke_icons::tool(tool) {
            Some(path) => crate::stroke_icons::paint(p, rect, path, ink),
            None => paint_stock_plank(p, rect, ink, Color32::TRANSPARENT),
        }
    });
}

fn paint_stock_plank(p: &egui::Painter, rect: Rect, ink: Color32, fill: Color32) {
    let scale = rect.width().min(rect.height()) / 24.;
    let xy = |x: f32, y: f32| rect.center() + egui::vec2(x - 12., y - 12.) * scale;
    let stroke = Stroke::new(1.6 * scale, ink);
    let left = xy(3., 13.);
    let right = xy(21., 8.);
    let front = xy(8., 16.);
    let front_bottom = xy(8., 19.);
    p.add(egui::Shape::convex_polygon(
        vec![left, xy(16., 5.), right, xy(21., 11.), front_bottom, xy(3., 16.)],
        fill,
        stroke,
    ));
    p.line(vec![left, front, right], stroke);
    p.line_segment([front, front_bottom], stroke);
    p.line(
        vec![xy(8.5, 12.5), xy(11., 11.), xy(13., 10.5), xy(16., 8.5)],
        Stroke::new(scale, ink),
    );
}

fn cached_icon(
    p: &egui::Painter,
    rect: Rect,
    kind: IconKind,
    paint: impl FnOnce(&egui::Painter, Rect),
) {
    if !p.is_visible() || !p.clip_rect().intersects(rect) {
        return;
    }
    let key = IconMeshKey {
        kind,
        size: rect.size(),
        appearance: Appearance::of(p.ctx()),
        pixels_per_point: p.ctx().pixels_per_point(),
    };
    let id = egui::Id::unique("static_icon_mesh_cache");
    let cached = p.ctx().data_mut(|data| {
        data.get_temp_mut_or_default::<IconMeshCache>(id)
            .entries
            .iter()
            .find(|(previous, _)| *previous == key)
            .map(|(_, meshes)| meshes.clone())
    });
    let meshes = cached.unwrap_or_else(|| {
        // Collect vector shapes offscreen without adding them to the UI layer.
        let scratch = egui::Context::default();
        scratch.set_global_style(p.ctx().global_style());
        key.appearance.store(&scratch);
        let collector = scratch.layer_painter(egui::LayerId::background());
        paint(&collector, Rect::from_min_size(Pos2::ZERO, key.size));
        let mut shapes = Vec::new();
        collector.for_each_shape(|shape| shapes.push(shape.clone()));
        // Keep cached UVs independent of the font atlas, which can grow later.
        let options = egui::epaint::TessellationOptions {
            prerasterized_discs: false,
            ..Default::default()
        };
        let meshes: Vec<_> =
            egui::epaint::Tessellator::new(key.pixels_per_point, options, [1, 1], Vec::new())
                .tessellate_shapes(shapes)
                .into_iter()
                .filter_map(|primitive| match primitive.primitive {
                    egui::epaint::Primitive::Mesh(mesh) => Some(mesh),
                    egui::epaint::Primitive::Callback(_) => None,
                })
                .collect();
        p.ctx().data_mut(|data| {
            let cache = data.get_temp_mut_or_default::<IconMeshCache>(id);
            // Resizing and zooming must not leave an unbounded set of meshes.
            if cache.entries.len() >= 128 {
                cache.entries.remove(0);
            }
            cache.entries.push((key, meshes.clone()));
        });
        meshes
    });
    for mut mesh in meshes {
        mesh.translate(rect.min.to_vec2());
        p.add(egui::Shape::mesh(mesh));
    }
}

fn scale_icon_shapes(p: &egui::Painter, center: Pos2, scale: f32) {
    // Each cached icon has its own vector layer. Scale geometry and strokes before tessellation.
    p.ctx().transform_layer_shapes(
        p.layer_id(),
        egui::emath::TSTransform::new(center.to_vec2() * (1. - scale), scale),
    );
}

fn paint_tool(p: &egui::Painter, rect: Rect, tool: Tool, colors: ToolPalette) {
    let ToolPalette {
        outline,
        red,
        blue,
        gold,
        yellow,
        pink,
        pink_edge,
        face,
        metal,
        warm_face,
    } = colors;
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.36;
    let xy = |x: f32, y: f32| c + egui::vec2(x * r, y * r);
    let color = match tool {
        Tool::Select => outline,
        Tool::TapeMeasure | Tool::Protractor | Tool::Chain | Tool::Lath | Tool::Square | Tool::Compass => gold,
        Tool::Erase
        | Tool::Clean
        | Tool::PushPull
        | Tool::Scale
        | Tool::Offset
        | Tool::Paint
        | Tool::GrainDirection
        | Tool::Flip
        | Tool::Dimensions
        | Tool::Text => blue,
        Tool::OuterShell | Tool::Union | Tool::Intersect | Tool::Trim | Tool::Split => blue,
        _ => red,
    };
    let stroke = Stroke::new(1.65, color);
    match tool {
        Tool::Select => select_arrow(p, rect, stroke),
        Tool::Line => {
            p.line_segment([xy(-0.75, 0.75), xy(0.55, -0.55)], Stroke::new(3.5, color));
            p.add(egui::Shape::convex_polygon(
                vec![xy(0.55, -0.55), xy(0.75, -0.95), xy(1., -0.7)],
                pink,
                Stroke::new(1., pink_edge),
            ));
            p.line_segment([xy(-0.75, 0.75), xy(-0.95, 0.95)], Stroke::new(2., gold));
            p.line_segment([xy(-0.9, 1.), xy(-0.25, 1.)], Stroke::new(1., outline));
        }
        Tool::Rectangle => {
            p.rect_filled(Rect::from_two_pos(xy(-1., -0.7), xy(1., 0.7)), 0, face);
            p.rect_stroke(
                Rect::from_two_pos(xy(-1., -0.7), xy(1., 0.7)),
                0,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        Tool::Sketch => paint_stock_plank(p, rect, outline, warm_face),
        Tool::Image => {
            p.rect_filled(Rect::from_two_pos(xy(-1., -0.8), xy(1., 0.8)), 0, face);
            p.rect_stroke(Rect::from_two_pos(xy(-1., -0.8), xy(1., 0.8)), 0, stroke, egui::StrokeKind::Inside);
            p.circle_filled(xy(0.5, -0.4), r * 0.17, gold);
            p.add(egui::Shape::line(vec![xy(-0.9, 0.65), xy(-0.3, -0.15), xy(0.15, 0.4), xy(0.5, 0.1), xy(0.9, 0.65)], stroke));
        }
        Tool::Circle => {
            p.circle_filled(c, r, face);
            p.circle_stroke(c, r, stroke);
        }
        Tool::Arc => {
            p.add(egui::Shape::line(
                (0..=16)
                    .map(|i| {
                        let angle = std::f32::consts::PI * i as f32 / 16.;
                        xy(angle.cos(), 0.55 - angle.sin())
                    })
                    .collect(),
                stroke,
            ));
        }
        Tool::Polygon => {
            p.add(egui::Shape::convex_polygon(
                (0..6)
                    .map(|i| {
                        let angle = i as f32 * std::f32::consts::TAU / 6.;
                        xy(angle.cos(), angle.sin())
                    })
                    .collect(),
                face,
                stroke,
            ));
        }
        Tool::Freehand => {
            p.add(egui::Shape::line(
                (0..25)
                    .map(|i| {
                        let x = i as f32 / 12. - 1.;
                        xy(x, (x * 5.).sin() * 0.65)
                    })
                    .collect(),
                stroke,
            ));
        }
        Tool::Erase | Tool::Clean => {
            p.add(egui::Shape::convex_polygon(
                vec![
                    xy(-0.9, 0.2),
                    xy(0.15, -0.85),
                    xy(0.95, -0.05),
                    xy(-0.1, 1.),
                ],
                blue,
                stroke,
            ));
            p.add(egui::Shape::convex_polygon(
                vec![
                    xy(-0.9, 0.2),
                    xy(-0.45, -0.25),
                    xy(0.35, 0.55),
                    xy(-0.1, 1.),
                ],
                face,
                stroke,
            ));
            p.line_segment([xy(-0.1, 1.), xy(0.95, 1.)], Stroke::new(1.2, blue));
        }
        Tool::PushPull => {
            p.add(egui::Shape::convex_polygon(
                vec![xy(-1., 0.5), xy(0., 0.), xy(1., 0.5), xy(0., 1.)],
                face,
                stroke,
            ));
            p.line_segment([xy(0., 0.44), xy(0., -0.59)], Stroke::new(2.1, red));
            p.add(egui::Shape::convex_polygon(
                vec![xy(0., -1.12), xy(-0.46, -0.53), xy(0.46, -0.53)],
                red,
                Stroke::NONE,
            ));
        }
        Tool::Flip => {
            p.line_segment([xy(0., -1.), xy(0., 1.)], Stroke::new(1.2, outline));
            for sign in [-1., 1.] {
                let (fill, edge) = if sign < 0. { (face, blue) } else { (pink, red) };
                p.add(egui::Shape::convex_polygon(
                    vec![xy(sign * 0.3, -0.7), xy(sign, 0.6), xy(sign * 0.3, 0.6)],
                    fill,
                    Stroke::new(1.65, edge),
                ));
            }
        }
        Tool::OuterShell | Tool::Union | Tool::Intersect | Tool::Trim | Tool::Split => {
            p.rect_filled(Rect::from_two_pos(xy(-1., -0.8), xy(0.3, 0.5)), 0, face);
            p.rect_filled(Rect::from_two_pos(xy(-0.3, -0.2), xy(1., 1.)), 0, warm_face);
            p.rect_stroke(
                Rect::from_two_pos(xy(-1., -0.8), xy(0.3, 0.5)),
                0,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.rect_stroke(
                Rect::from_two_pos(xy(-0.3, -0.2), xy(1., 1.)),
                0,
                Stroke::new(1.65, gold),
                egui::StrokeKind::Inside,
            );
            if tool == Tool::OuterShell {
                p.add(egui::Shape::closed_line(
                    vec![
                        xy(-1., -0.8),
                        xy(0.3, -0.8),
                        xy(0.3, -0.2),
                        xy(1., -0.2),
                        xy(1., 1.),
                        xy(-0.3, 1.),
                        xy(-0.3, 0.5),
                        xy(-1., 0.5),
                    ],
                    Stroke::new(2.3, outline),
                ));
            }
            if tool == Tool::Union {
                p.line_segment([xy(0.5, -1.), xy(0.5, -0.45)], stroke);
                p.line_segment([xy(0.23, -0.72), xy(0.77, -0.72)], stroke);
            }
            if tool == Tool::Intersect {
                p.rect_filled(Rect::from_two_pos(xy(-0.3, -0.2), xy(0.3, 0.5)), 0, color);
            }
            if tool == Tool::Trim {
                p.line_segment([xy(0.3, -0.2), xy(0.3, 0.5)], Stroke::new(3., red));
            }
            if tool == Tool::Split {
                p.line_segment([xy(-0.1, -1.), xy(-0.1, 1.1)], Stroke::new(2.5, red));
            }
        }
        Tool::Scale => {
            p.rect_stroke(
                Rect::from_two_pos(xy(-0.9, -0.9), xy(0.9, 0.9)),
                0,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.arrow(
                xy(-0.45, 0.45),
                egui::vec2(r * 1.1, -r * 1.1),
                Stroke::new(1.65, red),
            );
            for (x, y) in [(-0.9, -0.9), (-0.9, 0.9), (0.9, 0.9), (0.9, -0.9)] {
                p.rect_filled(
                    Rect::from_center_size(xy(x, y), egui::vec2(4., 4.)),
                    0,
                    color,
                );
            }
        }
        Tool::Offset => {
            for scale in [1., 0.45] {
                p.rect_stroke(
                    Rect::from_two_pos(xy(-scale, -scale), xy(scale, scale)),
                    0,
                    if scale == 1. {
                        stroke
                    } else {
                        Stroke::new(1.65, red)
                    },
                    egui::StrokeKind::Inside,
                );
            }
        }
        Tool::Move => {
            p.line_segment([xy(-0.64, 0.), xy(0.64, 0.)], stroke);
            p.line_segment([xy(0., -0.64), xy(0., 0.64)], stroke);
            for direction in [egui::Vec2::X, egui::Vec2::Y, -egui::Vec2::X, -egui::Vec2::Y] {
                let base = c + direction * (r * 0.57);
                let half_width = egui::vec2(-direction.y, direction.x) * (r * 0.34);
                p.add(egui::Shape::convex_polygon(
                    vec![c + direction * r, base + half_width, base - half_width],
                    color,
                    Stroke::NONE,
                ));
            }
        }
        Tool::Rotate => {
            let start_angle = -2.5;
            let end_angle: f32 = 2.2;
            let points: Vec<_> = (0..=28)
                .map(|i| {
                    let angle = egui::lerp(start_angle..=end_angle, i as f32 / 28.);
                    xy(angle.cos() * 0.85, angle.sin() * 0.85)
                })
                .collect();
            let end = points[28];
            let (sin, cos) = end_angle.sin_cos();
            let tangent = egui::vec2(-sin, cos);
            let half_width = egui::vec2(cos, sin) * (r * 0.32);
            let base = end - tangent * (r * 0.05);
            p.add(egui::Shape::line(points, stroke));
            p.add(egui::Shape::convex_polygon(
                vec![end + tangent * (r * 0.47), base + half_width, base - half_width],
                color,
                Stroke::NONE,
            ));
            p.circle_filled(c, 2., red);
        }
        Tool::Router => {
            // Classic bearing-guided bit: steel shank, carbide cutting head,
            // flute and pilot bearing, legible in both the rail and cursor.
            p.rect_filled(Rect::from_min_max(xy(-0.22, -1.), xy(0.22, -0.15)), 1., metal);
            p.rect_stroke(Rect::from_min_max(xy(-0.22, -1.), xy(0.22, -0.15)), 1.,
                Stroke::new(1.3, outline), egui::StrokeKind::Inside);
            p.add(egui::Shape::convex_polygon(
                vec![xy(-0.58, -0.17), xy(0.58, -0.17), xy(0.58, 0.25),
                    xy(0.28, 0.67), xy(-0.28, 0.67), xy(-0.58, 0.25)],
                red, Stroke::new(1.3, outline),
            ));
            p.line_segment([xy(0.15, -0.12), xy(-0.12, 0.59)], Stroke::new(2., metal));
            p.line_segment([xy(0., 0.67), xy(0., 0.85)], Stroke::new(2., outline));
            p.rect_filled(Rect::from_min_max(xy(-0.3, 0.83), xy(0.3, 1.05)), 1., metal);
            p.rect_stroke(Rect::from_min_max(xy(-0.3, 0.83), xy(0.3, 1.05)), 1.,
                Stroke::new(1.3, outline), egui::StrokeKind::Inside);
        }
        Tool::WoodGlue => {
            p.add(egui::Shape::line(
                vec![xy(-0.85, 0.45), xy(-0.45, 0.05), xy(-0.05, 0.45), xy(0.35, 0.05), xy(0.8, 0.45)],
                Stroke::new(2., gold),
            ));
            p.add(egui::Shape::convex_polygon(
                vec![xy(-0.23, -0.7), xy(0., -1.), xy(0.23, -0.7), xy(0., -0.36)],
                gold, Stroke::NONE,
            ));
        }
        Tool::Paint => {
            let bucket = |x: f32, y: f32| {
                let diagonal = std::f32::consts::FRAC_1_SQRT_2;
                xy((x - y) * diagonal - 0.18, (x + y) * diagonal - 0.04)
            };
            p.add(egui::Shape::line(
                (0..=16)
                    .map(|i| {
                        let angle = i as f32 * std::f32::consts::PI / 16.;
                        bucket(0.56 * angle.cos(), -0.43 - 0.57 * angle.sin())
                    })
                    .collect(),
                Stroke::new(1.4, outline),
            ));
            p.add(egui::Shape::convex_polygon(
                vec![
                    bucket(-0.64, -0.48),
                    bucket(0.64, -0.48),
                    bucket(0.48, 0.65),
                    bucket(-0.48, 0.65),
                ],
                metal,
                stroke,
            ));
            p.add(egui::Shape::convex_polygon(
                (0..24)
                    .map(|i| {
                        let angle = i as f32 * std::f32::consts::TAU / 24.;
                        bucket(0.64 * angle.cos(), -0.48 + 0.16 * angle.sin())
                    })
                    .collect(),
                blue,
                Stroke::new(1.1, blue),
            ));
            p.add(egui::Shape::line(
                vec![bucket(0.64, -0.48), xy(0.94, 0.16), xy(0.98, 0.36)],
                stroke,
            ));
            p.add(egui::Shape::convex_polygon(
                vec![
                    xy(0.98, 0.4),
                    xy(1.12, 0.63),
                    xy(1.18, 0.79),
                    xy(1.14, 0.94),
                    xy(0.98, 1.04),
                    xy(0.82, 0.94),
                    xy(0.78, 0.79),
                    xy(0.84, 0.63),
                ],
                blue,
                Stroke::NONE,
            ));
        }
        Tool::TapeMeasure => {
            p.rect_filled(Rect::from_two_pos(xy(-0.9, -0.8), xy(0.5, 0.6)), 3, yellow);
            p.rect_stroke(
                Rect::from_two_pos(xy(-0.9, -0.8), xy(0.5, 0.6)),
                3,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.circle_filled(xy(-0.2, -0.1), r * 0.35, metal);
            p.circle_stroke(xy(-0.2, -0.1), r * 0.35, Stroke::new(1.2, outline));
            p.add(egui::Shape::line(
                vec![xy(0.5, 0.3), xy(1., 0.3), xy(1., 0.9), xy(-0.1, 0.9)],
                Stroke::new(1.65, outline),
            ));
            for x in [0.2, 0.5, 0.8] {
                p.line_segment([xy(x, 0.9), xy(x, 0.65)], Stroke::new(1.2, outline));
            }
        }
        Tool::Lath => {
            let curve: Vec<_> = (0..=16)
                .map(|i| { let x = i as f32 / 8. - 1.; xy(x * 0.95, 0.6 - 1.2 * (x * std::f32::consts::FRAC_PI_2).cos()) })
                .collect();
            p.add(egui::Shape::line(curve, Stroke::new(3.2, yellow)));
            p.line_segment([xy(-0.95, 0.6), xy(0.95, 0.6)], Stroke::new(1.2, outline));
            for at in [xy(-0.95, 0.6), xy(0.95, 0.6)] {
                p.circle_filled(at, r * 0.14, metal);
                p.circle_stroke(at, r * 0.14, Stroke::new(1.2, outline));
            }
        }
        Tool::Chain => {
            let curve: Vec<_> = (0..=16)
                .map(|i| { let x = i as f32 / 8. - 1.; xy(x * 0.9, 1.7 * x * x - 0.85) })
                .collect();
            p.add(egui::Shape::line(curve, Stroke::new(2.2, gold)));
            p.line_segment([xy(-1., 0.85), xy(1., 0.85)], Stroke::new(1.2, outline));
            for at in [xy(-0.9, 0.85), xy(0., -0.85), xy(0.9, 0.85)] {
                p.circle_filled(at, r * 0.16, metal);
                p.circle_stroke(at, r * 0.16, Stroke::new(1.2, outline));
            }
        }
        Tool::Compass => {
            for end in [xy(-0.65, 0.85), xy(0.65, 0.85)] {
                p.line_segment([xy(0., -0.6), end], Stroke::new(3.4, outline));
                p.line_segment([xy(0., -0.6), end], Stroke::new(1.6, metal));
            }
            p.line_segment([xy(0., -1.), xy(0., -0.6)], Stroke::new(2.2, outline));
            p.circle_filled(xy(0., -0.6), r * 0.2, gold);
            p.circle_stroke(xy(0., -0.6), r * 0.2, Stroke::new(1.2, outline));
        }
        Tool::Square => {
            // A steel blade up from a wooden stock.
            for (from, to, fill) in [(xy(-0.35, -0.95), xy(0.05, 0.5), metal), (xy(-0.9, 0.35), xy(0.95, 0.85), yellow)] {
                let part = Rect::from_two_pos(from, to);
                p.rect_filled(part, 0., fill);
                p.rect_stroke(part, 0., Stroke::new(1.2, outline), egui::StrokeKind::Middle);
            }
            for y in [-0.65, -0.35, -0.05] {
                p.line_segment([xy(-0.12, y), xy(0.05, y)], Stroke::new(1., outline));
            }
        }
        Tool::Protractor => {
            p.add(egui::Shape::convex_polygon(
                (0..=24)
                    .map(|i| {
                        let angle = i as f32 * std::f32::consts::PI / 24.;
                        xy(angle.cos(), -angle.sin() + 0.4)
                    })
                    .collect(),
                yellow,
                stroke,
            ));
            for i in 0..=6 {
                let a = i as f32 * std::f32::consts::PI / 6.;
                p.line_segment(
                    [
                        xy(a.cos(), -a.sin() + 0.4),
                        xy(a.cos() * 0.72, -a.sin() * 0.72 + 0.4),
                    ],
                    stroke,
                );
            }
            p.circle_filled(xy(0., 0.4), 2., outline);
        }
        Tool::Text => {
            p.line_segment([xy(-0.9, 0.8), xy(0., -0.1)], stroke);
            p.line_segment([xy(-0.9, 0.8), xy(-0.75, 0.25)], stroke);
            p.line_segment([xy(-0.9, 0.8), xy(-0.35, 0.65)], stroke);
            p.line_segment([xy(-0.15, -0.85), xy(0.95, -0.85)], stroke);
            p.line_segment([xy(0.4, -0.85), xy(0.4, 0.55)], stroke);
            p.line_segment([xy(0.1, 0.55), xy(0.7, 0.55)], stroke);
        }
        Tool::Dimensions => {
            for x in [-0.8, 0.8] {
                p.line_segment([xy(x, -0.9), xy(x, 0.9)], Stroke::new(1.2, outline));
            }
            p.line_segment([xy(-0.8, -0.3), xy(0.8, -0.3)], stroke);
            p.line_segment([xy(-1., 0.), xy(-0.6, -0.6)], stroke);
            p.line_segment([xy(0.6, 0.), xy(1., -0.6)], stroke);
            p.line_segment([xy(-0.4, 0.6), xy(0.4, 0.6)], Stroke::new(1.65, outline));
            for x in [-0.8, 0.8] {
                p.circle_filled(xy(x, -0.3), 2., red);
            }
        }
        Tool::GrainDirection => {
            for y in [-0.55, 0., 0.55] {
                p.line_segment([xy(-0.85, y + 0.2), xy(0.85, y - 0.2)], stroke);
            }
        }
        Tool::Walk => {
            // A side-on stride stays recognizable even at toolbar size.
            let limb = Stroke::new(1.9, color);
            p.circle_filled(xy(0.2, -0.8), r * 0.2, color);
            for points in [
                [(0.1, -0.42), (-0.12, -0.08), (-0.18, 0.25)],
                [(0.08, -0.38), (0.4, -0.08), (0.72, -0.08)],
                [(0.06, -0.38), (-0.42, -0.23), (-0.62, 0.12)],
                [(-0.18, 0.25), (0.27, 0.49), (0.48, 0.96)],
                [(-0.18, 0.25), (-0.37, 0.68), (-0.72, 0.96)],
            ] {
                p.add(egui::Shape::line(
                    points.into_iter().map(|(x, y)| xy(x, y)).collect(),
                    limb,
                ));
            }
        }
        Tool::Orbit => {
            p.add(egui::Shape::ellipse_stroke(
                c,
                egui::vec2(r, r * 0.48),
                stroke,
            ));
            p.add(egui::Shape::ellipse_stroke(
                c,
                egui::vec2(r * 0.48, r),
                stroke,
            ));
            p.circle_filled(c, 2., red);
        }
    }
}
pub fn logo(p: &egui::Painter, rect: Rect) {
    cached_icon(p, rect, IconKind::Logo, super::brand_mark::paint);
}

pub fn face_icon(p: &egui::Painter, c: Pos2, fill: Color32, outline: Color32) {
    cached_icon(
        p,
        Rect::from_center_size(c, egui::Vec2::splat(32.)),
        IconKind::Face(fill, outline),
        |p, rect| paint_face_icon(p, rect.center(), fill, outline),
    );
}

fn paint_face_icon(p: &egui::Painter, c: Pos2, fill: Color32, outline: Color32) {
    p.add(egui::Shape::convex_polygon(
        [(-8., 4.), (-3., -5.), (8., -5.), (3., 4.)]
            .map(|(x, y)| c + egui::vec2(x, y))
            .to_vec(),
        fill,
        Stroke::new(1.5, outline),
    ));
}

// Disclosure persistence keys vary by location; the shared editor keeps the
// same icon and palette in Settings and Materials.
pub(super) fn section_icon(id: &str) -> &str {
    match id {
        "time_estimates_joinery" => "connections/wood_joinery",
        "time_estimates_router" => "router",
        "settings/treatment/sanding" | "entity/treatment/sanding" => "time_estimates_sanding",
        "settings/treatment/finishing" | "entity/treatment/finishing" => "time_estimates_finishing",
        "settings/treatment/pre_stain" | "entity/treatment/pre_stain" => "time_estimates_pre_stain",
        "settings/treatment/stain" | "entity/treatment/stain" => "time_estimates_stain",
        "settings/treatment/varnish" | "entity/treatment/varnish" => "time_estimates_varnish",
        _ => id,
    }
}

pub(crate) fn button_icon(icon: &'static str, color: Color32) -> egui::Atom<'static> {
    egui::Atom::paint(egui::Vec2::splat(16.), move |ui, args| {
        sized_line_icon(ui.painter(), args.rect.center(), icon, color, 18.);
    })
}

/// Text and a compact line icon, with the same spacing as sidebar action buttons.
pub(crate) fn labeled_button(
    icon: &'static str,
    label: impl Into<egui::WidgetText>,
    color: Color32,
) -> egui::Button<'static> {
    let icon = button_icon(icon, color);
    egui::Button::new((icon, label.into())).gap(6.)
}

pub fn line_icon(p: &egui::Painter, c: Pos2, kind: &str, color: Color32) {
    sized_line_icon(p, c, kind, color, 32.);
}

/// Compact icons shared by the main menu and context menus. They all use one
/// quiet ink, so that only destructive actions stand out.
pub fn menu_icon(p: &egui::Painter, c: Pos2, kind: &str) {
    let color = if kind == "delete" {
        ToolPalette::for_painter(p).red
    } else {
        crate::theme::Palette::for_painter(p).muted
    };
    sized_line_icon(p, c, kind, color, 26.);
}

pub(super) fn sized_line_icon(p: &egui::Painter, c: Pos2, kind: &str, color: Color32, size: f32) {
    let kind = section_icon(kind);
    cached_icon(
        p,
        Rect::from_center_size(c, egui::Vec2::splat(size)),
        IconKind::Line(kind.to_owned(), color),
        |p, rect| {
            if let Some(path) = crate::stroke_icons::line(kind) {
                // The drawing leaves the same margin as the other icons.
                let rect = Rect::from_center_size(rect.center(), rect.size() * 0.625);
                crate::stroke_icons::paint(p, rect, path, color);
                return;
            }
            paint_line_icon(p, rect.center(), kind, color);
            if size != 32. {
                scale_icon_shapes(p, rect.center(), size / 32.);
            }
        },
    );
}

/// Window buttons, and icons whose fill carries a meaning.
fn paint_line_icon(p: &egui::Painter, c: Pos2, kind: &str, color: Color32) {
    let s = Stroke::new(1.5, color);
    let at = |x: f32, y: f32| c + egui::vec2(x, y);
    match kind {
        "sheet_layout" | "title_block" => {
            p.rect_stroke(Rect::from_min_max(at(-9., -7.), at(9., 7.)), 2, s, egui::StrokeKind::Inside);
            if kind == "sheet_layout" {
                p.line_segment([at(-2., -6.), at(-2., 6.)], s);
                p.line_segment([at(-2., 0.), at(8., 0.)], s);
            } else {
                // The stamp sits in the bottom right of the printed sheet.
                p.add(egui::Shape::line(vec![at(-3., 6.), at(-3., 1.), at(8., 1.)], s));
                p.line_segment([at(3., 1.), at(3., 6.)], s);
            }
        }
        "parts_schedule" => {
            p.rect_stroke(Rect::from_min_max(at(-7., -7.), at(7., 9.)), 2, s, egui::StrokeKind::Inside);
            p.rect_filled(Rect::from_min_max(at(-3.5, -9.), at(3.5, -5.)), 1, color);
            for y in [-2., 2., 6.] {
                p.circle_filled(at(-3.5, y), 1., color);
                p.line_segment([at(-1., y), at(4., y)], s);
            }
        }
        "assembly_sequence" => {
            for y in [-6., 0., 6.] {
                p.circle_stroke(at(-6., y), 2., s);
                p.line_segment([at(-1., y), at(8., y)], s);
            }
            for y in [-4., 2.] {
                p.line_segment([at(-6., y), at(-6., y + 2.)], s);
            }
        }
        "sheet_note" => {
            p.add(egui::Shape::closed_line(
                vec![at(-7., -8.), at(7., -8.), at(7., 2.), at(1., 8.), at(-7., 8.)], s,
            ));
            p.add(egui::Shape::line(vec![at(7., 2.), at(1., 2.), at(1., 8.)], s));
            for (y, end) in [(-4., 4.), (0., 0.)] {
                p.line_segment([at(-4., y), at(end, y)], s);
            }
        }
        "part_indicator" => {
            p.line_segment([at(-8., 8.), at(-1., 1.)], s);
            p.circle_stroke(at(3., -3.), 6., s);
            p.add(egui::Shape::line(vec![at(1., -4.), at(3., -6.), at(3., 0.)], s));
        }
        "group_filled" => {
            p.rect_filled(Rect::from_min_max(at(-8., -3.), at(8., 6.)), 0, color);
            p.add(egui::Shape::convex_polygon(
                vec![at(-8., -6.), at(-3., -6.), at(-1., -3.), at(-8., -3.)],
                color,
                Stroke::NONE,
            ));
        }
        "minimize" => {
            p.line_segment([c + egui::vec2(-6., 0.), c + egui::vec2(6., 0.)], s);
        }
        "maximize" | "restore" => {
            let rect = Rect::from_center_size(c, egui::vec2(12., 12.));
            if kind == "restore" {
                p.add(egui::Shape::line(
                    vec![
                        rect.left_top() + egui::vec2(3., 0.),
                        rect.left_top() + egui::vec2(3., -3.),
                        rect.right_top() + egui::vec2(3., -3.),
                        rect.right_bottom() + egui::vec2(3., -3.),
                        rect.right_bottom(),
                    ],
                    s,
                ));
            }
            p.rect_stroke(rect, 0, s, egui::StrokeKind::Inside);
        }
        "close" => {
            p.line_segment([c + egui::vec2(-5., -5.), c + egui::vec2(5., 5.)], s);
            p.line_segment([c + egui::vec2(-5., 5.), c + egui::vec2(5., -5.)], s);
        }
        "sidebar_open" | "sidebar_closed" => {
            p.rect_stroke(
                Rect::from_center_size(c, egui::vec2(18., 15.)),
                2,
                s,
                egui::StrokeKind::Inside,
            );
            p.line_segment([at(3., -7.), at(3., 7.)], s);
            if kind == "sidebar_open" {
                p.rect_filled(Rect::from_min_max(at(3., -6.), at(8., 6.)), 0, color);
            }
        }
        "error" => {
            p.circle_filled(c, 8., color);
            let cross = Stroke::new(1.8, Color32::WHITE);
            p.line_segment([at(-3., -3.), at(3., 3.)], cross);
            p.line_segment([at(-3., 3.), at(3., -3.)], cross);
        }
        "warning" => {
            p.add(egui::Shape::convex_polygon(
                vec![at(0., -9.), at(9., 7.), at(-9., 7.)],
                color,
                Stroke::NONE,
            ));
            let ink = Color32::from_rgb(65, 36, 0);
            p.line_segment([at(0., -3.5), at(0., 1.)], Stroke::new(1.8, ink));
            p.circle_filled(at(0., 4.), 1., ink);
        }
        _ => {}
    }
}

/// Every icon of the interface, for tests and visual review.
#[cfg(test)]
pub(crate) const ALL_TOOLS: [Tool; 33] = [
    Tool::Select,
    Tool::Line,
    Tool::Rectangle,
    Tool::Sketch,
    Tool::Image,
    Tool::Circle,
    Tool::Polygon,
    Tool::Freehand,
    Tool::Arc,
    Tool::PushPull,
    Tool::Flip,
    Tool::OuterShell,
    Tool::Union,
    Tool::Intersect,
    Tool::Trim,
    Tool::Split,
    Tool::Scale,
    Tool::Offset,
    Tool::Move,
    Tool::Rotate,
    Tool::Paint,
    Tool::TapeMeasure,
    Tool::Protractor,
    Tool::Chain,
    Tool::Dimensions,
    Tool::Text,
    Tool::Erase,
    Tool::Orbit,
    Tool::GrainDirection,
    Tool::Walk,
    Tool::WoodGlue,
    Tool::Router,
    Tool::Clean,
];
#[cfg(test)]
pub(crate) const LINE_ICONS: [&str; 102] = [
    "cut_list",
    "receipt",
    "plan_list",
    "printer",
    "router",
    "clean_aligned",
    "new",
    "open",
    "save",
    "import",
    "export",
    "cut",
    "copy",
    "duplicate",
    "paste",
    "delete",
    "rename",
    "lock",
    "unlock",
    "screenshot",
    "share",
    "info",
    "connections/fasteners",
    "connections/wood_joinery",
    "fullscreen",
    "exit_fullscreen",
    "suggest_feature",
    "export_pdf",
    "settings",
    "settings_general",
    "settings_mouse",
    "settings_monitor",
    "settings_cube",
    "settings_plug",
    "settings_tools",
    "settings_brush",
    "settings_palette",
    "settings_language",
    "settings_saved",
    "settings_hardware",
    "settings_stock",
    "settings/stock/wood",
    "materials",
    "material_drop",
    "settings_colors",
    "entity_appearance",
    "account",
    "diagnostics",
    "settings_navigation",
    "settings_shortcuts",
    "grid",
    "search",
    "magnet",
    "eye_closed",
    "eye",
    "outliner",
    "time_estimates_sanding",
    "time_estimates_finishing",
    "settings/stock/finishes",
    "time_estimates_pre_stain",
    "time_estimates_stain",
    "time_estimates_varnish",
    "time_cost_estimates",
    "entity_info",
    "group",
    "group_filled",
    "components",
    "component",
    "geometry",
    "edge",
    "face",
    "text",
    "units",
    "dimension",
    "tags",
    "view",
    "view_camera",
    "display",
    "edge_style",
    "sections",
    "fog",
    "display_environment",
    "minimize",
    "maximize",
    "restore",
    "close",
    "history",
    "apply",
    "undo",
    "redo",
    "origin",
    "fit",
    "fit_selection",
    "sun",
    "shadows",
    "moon",
    "sidebar_open",
    "sidebar_closed",
    "home",
    "error",
    "warning",
    "reference_volume",
];

#[cfg(test)]
mod tool_mesh_tests {
    use super::*;

    #[test]
    fn browser_cursor_export_keeps_vector_geometry_for_every_tool() {
        let ctx = egui::Context::default();
        let p = ctx.layer_painter(egui::LayerId::background());
        for tool in Tool::ALL {
            tool_vectors(
                &p,
                Rect::from_min_size(Pos2::ZERO, egui::Vec2::splat(28.)),
                tool,
            );
        }
        let mut count = 0;
        p.for_each_shape(|shape| {
            assert!(!matches!(shape.shape, egui::Shape::Mesh(_)));
            count += 1;
        });
        assert!(count >= Tool::ALL.len());
    }

    #[test]
    fn text_icon_can_be_cached_without_initialized_fonts() {
        let ctx = egui::Context::default();
        let painter = ctx.layer_painter(egui::LayerId::background());
        line_icon(&painter, egui::pos2(30., 30.), "text", Color32::WHITE);
        ctx.data_mut(|data| {
            let cache = data.get_temp_mut_or_default::<IconMeshCache>(egui::Id::unique(
                "static_icon_mesh_cache",
            ));
            assert_eq!(cache.entries.len(), 1);
            assert!(!cache.entries[0].1.is_empty());
            assert!(cache.entries[0].1.iter().flat_map(|mesh| &mesh.vertices)
                .all(|vertex| vertex.uv == egui::epaint::WHITE_UV));
        });
    }

    #[test]
    fn all_tools_reuse_meshes_and_keep_texture_coordinates_at_white_pixel() {
        let ctx = egui::Context::default();
        let p = ctx.layer_painter(egui::LayerId::background());
        let rect = Rect::from_min_size(egui::pos2(100., 80.), egui::vec2(28., 28.));
        for tool in Tool::ALL {
            ui_tool(&p, rect, tool);
            ui_tool(&p, rect.translate(egui::vec2(20., 30.)), tool);
        }
        ctx.data_mut(|data| {
            let cache = data.get_temp_mut_or_default::<IconMeshCache>(egui::Id::unique(
                "static_icon_mesh_cache",
            ));
            assert_eq!(cache.entries.len(), Tool::ALL.len());
            for (_, meshes) in &cache.entries {
                assert!(!meshes.is_empty());
                assert!(meshes.iter().all(|mesh| !mesh.indices.is_empty()));
                assert!(
                    meshes
                        .iter()
                        .flat_map(|mesh| &mesh.vertices)
                        .all(|v| v.uv == egui::epaint::WHITE_UV)
                );
            }
        });
    }

    #[test]
    fn shared_icons_reuse_geometry_across_panels_and_colors_refresh() {
        let ctx = egui::Context::default();
        let p = ctx.layer_painter(egui::LayerId::background());
        for center in [egui::pos2(20., 20.), egui::pos2(200., 300.)] {
            line_icon(&p, center, "undo", Color32::WHITE);
            logo(&p, Rect::from_center_size(center, egui::Vec2::splat(32.)));
            face_icon(&p, center, Color32::BLUE, Color32::WHITE);
            sized_line_icon(&p, center, "lock", Color32::RED, 24.);
        }
        line_icon(&p, egui::pos2(30., 30.), "undo", Color32::RED);
        ctx.data_mut(|data| {
            let cache = data.get_temp_mut_or_default::<IconMeshCache>(egui::Id::unique(
                "static_icon_mesh_cache",
            ));
            assert_eq!(cache.entries.len(), 5);
            assert!(cache.entries.iter().all(|(_, meshes)| !meshes.is_empty()));
        });
    }

    #[test]
    fn theme_size_and_scale_invalidate_cached_icons_and_cache_is_bounded() {
        let ctx = egui::Context::default();
        let p = ctx.layer_painter(egui::LayerId::background());
        let paint = |size| {
            ui_tool(
                &p,
                Rect::from_min_size(Pos2::ZERO, egui::Vec2::splat(size)),
                Tool::Line,
            )
        };
        paint(28.);
        let mut style = (*ctx.global_style()).clone();
        style.visuals.dark_mode = !style.visuals.dark_mode;
        ctx.set_global_style(style);
        paint(28.);
        ctx.set_pixels_per_point(2.);
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
        output.textures_delta.clear();
        paint(28.);
        ctx.data_mut(|data| {
            assert_eq!(
                data.get_temp_mut_or_default::<IconMeshCache>(egui::Id::unique(
                    "static_icon_mesh_cache"
                ))
                .entries
                .len(),
                3
            );
        });
        for size in 30..200 {
            paint(size as f32);
        }
        ctx.data_mut(|data| {
            assert_eq!(
                data.get_temp_mut_or_default::<IconMeshCache>(egui::Id::unique(
                    "static_icon_mesh_cache"
                ))
                .entries
                .len(),
                128
            );
        });
    }
}
