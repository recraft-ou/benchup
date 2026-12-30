//! Small, bounded illustrations inside the library dialog. Model geometry and
//! picking still go through the normal retained viewport renderer.
use super::*;
use egui::{Painter, Shape, pos2, vec2};

pub(super) const WOOD: Color32 = Color32::from_rgb(239, 211, 173);
const RAIL: Color32 = Color32::from_rgb(206, 149, 93);
const EDGE: Color32 = Color32::from_rgb(113, 72, 40);
pub(super) const RED: Color32 = Color32::from_rgb(216, 61, 46);

// Fill monotone spans in a single mesh, avoiding seams across arcs.
fn spans(p: &Painter, path: &[Pos2], far: impl Fn(Pos2) -> Pos2, fill: Color32) {
    let mut mesh = egui::Mesh::default();
    for ab in path.windows(2) {
        let base = mesh.vertices.len() as u32;
        for v in [ab[0], ab[1], far(ab[1]), far(ab[0])] {
            mesh.colored_vertex(v, fill);
        }
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    p.add(Shape::mesh(mesh));
}

fn grain(p: &Painter, a: Pos2, b: Pos2, across: Vec2) {
    let n = (across.length() / 2.2).min(110.) as usize;
    for i in 1..n {
        let origin = a + across * (i as f32 / n as f32);
        let offset = (b - a).rot90().normalized();
        let path = (0..=14)
            .map(|j| {
                let t = j as f32 / 14.;
                origin
                    + (b - a) * t
                    + offset * ((i as f32 * 0.3 + t * 6.).sin() + (t * 14. + i as f32).cos() * 0.4)
            })
            .collect();
        p.add(Shape::line(
            path,
            Stroke::new(
                0.7,
                if i % 3 == 0 {
                    Color32::from_white_alpha(60)
                } else {
                    Color32::from_black_alpha(22)
                },
            ),
        ));
    }
}

pub(super) fn joint(ui: &egui::Ui, rect: Rect, s: &Settings, gap: f32, unit: Option<UnitSettings>) {
    let pair = paired(s);
    let Ok(left) = contour(s, false) else {
        return;
    };
    let p = ui.painter_at(rect);
    let colors = Palette::for_ui(ui);
    let mini = unit.is_none();
    let h = stock(s) as f32;
    let depth = left.iter().map(|v| v.x as f32).fold(0., f32::max);
    let run = (h * 1.45).max(depth * 1.65);
    let width = if pair {
        2. * run + h * 1.45
    } else {
        run * 1.45
    };
    let scale = (rect.width() * (if mini { 0.94 } else { 0.84 }) / width)
        .min(rect.height() * (if mini { 0.78 } else { 0.5 }) / h);
    let gap = if pair { gap * h * 1.45 } else { 0. };
    let at = |x: f32, y: f32| rect.center() + vec2(x, y - h * 0.5) * scale;
    let label = |pos: Pos2, text: &str| {
        p.text(pos, Align2::CENTER_CENTER, text, semibold(13.), colors.ink);
    };
    let left_x = if pair { -gap / 2. } else { width / 2. };
    if pair && gap > 0. && !mini {
        let offset = if s.reverse {
            h - (s.offset + s.width) as f32
        } else {
            s.offset as f32
        };
        for y in [offset, offset + s.width as f32, h] {
            p.extend(Shape::dashed_line(
                &[at(left_x, y), at(-left_x, y)],
                Stroke::new(1., colors.muted),
                5.,
                4.,
            ));
        }
    }
    let mut active = vec![];
    for right in [false, true] {
        if right && !pair {
            break;
        }
        let path = if right {
            let Ok(path) = contour(s, true) else {
                return;
            };
            path
        } else {
            left.clone()
        };
        // Cope is the complementary depth measured from the rail's end.
        let x = if right { -left_x } else { left_x };
        let far = if !pair {
            -width / 2.
        } else if right {
            x + run
        } else {
            x - run
        };
        let points: Vec<_> = path
            .iter()
            .map(|v| {
                at(
                    x - if right {
                        depth - v.x as f32
                    } else {
                        v.x as f32
                    },
                    v.y as f32,
                )
            })
            .collect();
        let top = at(far, 0.);
        let base = at(far, h);
        let wood = if right { RAIL } else { WOOD };
        spans(&p, &points, |v| pos2(top.x, v.y), wood);
        let mut outline = vec![top];
        outline.extend(&points);
        outline.push(base);
        p.add(Shape::closed_line(outline, Stroke::new(1., EDGE)));
        if right == cope(s) {
            active = points;
        }
        if !mini && pair {
            let start = at(far * 0.79, 0.);
            let end = pos2(start.x, rect.top() + 36.);
            p.line_segment([start, end], Stroke::new(1., colors.muted));
            p.circle_filled(start, 2.5, colors.muted);
            label(
                end - vec2(0., 12.),
                if right {
                    tr!("bits.rail")
                } else {
                    tr!("bits.stile")
                },
            );
        }
    }
    if !mini || rect.width() > 60. {
        p.add(Shape::line(
            active.clone(),
            Stroke::new(4., Color32::from_white_alpha(200)),
        ));
        p.add(Shape::line(active, Stroke::new(2.35, RED)));
    }
    if let Some(unit) = unit
        && pair
    {
        let off = if s.reverse {
            h - (s.offset + s.width) as f32
        } else {
            s.offset as f32
        };
        let x = run + gap * 0.5;
        let a = at(x, off) + vec2(6., 0.);
        let b = at(x, off + s.width as f32) + vec2(6., 0.);
        p.line_segment([a, b], Stroke::new(1., colors.muted));
        for v in [a, b] {
            p.line_segment(
                [v - vec2(3., -3.), v + vec2(3., -3.)],
                Stroke::new(1., colors.muted),
            );
        }
        p.text(
            a.lerp(b, 0.5) - vec2(15., 0.),
            Align2::RIGHT_CENTER,
            length(s.width, unit),
            semibold(12.),
            EDGE,
        );
    }
    if let Some(unit) = unit {
        let caption = if pair {
            format!(
                "{}  {} × {}",
                tr!("router.groove"),
                length(s.width, unit),
                length(s.depth, unit)
            )
        } else {
            format!("{}  {}", tr!("bits.cut"), length(depth as f64, unit))
        };
        label(rect.center_bottom() - vec2(0., 21.), &caption);
        let a = at(left_x - depth, 0.) - vec2(0., 15.);
        let b = at(left_x, 0.) - vec2(0., 15.);
        p.line_segment([a, b], Stroke::new(1., colors.muted));
        for v in [a, b] {
            p.line_segment(
                [v - vec2(3., -3.), v + vec2(3., -3.)],
                Stroke::new(1., colors.muted),
            );
        }
        label(a.lerp(b, 0.5) - vec2(0., 12.), &length(depth as f64, unit));
        // Anchor the thickness to the outside face so it follows the
        // stile as the joint opens and never crosses the groove.
        let outside = if pair { left_x - run } else { -width / 2. };
        let a = at(outside, 0.) + vec2(10., 0.);
        let b = at(outside, h) + vec2(10., 0.);
        let measure = Stroke::new(1., EDGE);
        p.line_segment([a, b], measure);
        for v in [a, b] {
            p.line_segment([v - vec2(3., -3.), v + vec2(3., -3.)], measure);
        }
        let thickness = length(h as f64, unit);
        if (left_x - depth - outside) * scale > 90. {
            p.text(
                a.lerp(b, 0.5) + vec2(7., 0.),
                Align2::LEFT_CENTER,
                thickness,
                semibold(12.),
                EDGE,
            );
        } else {
            label(b + vec2(20., 16.), &thickness);
        }
    }
}

pub(super) fn door(ui: &egui::Ui, rect: Rect, s: &Settings) {
    let p = ui.painter_at(rect);
    let h = (rect.height() - 40.).min(rect.width() * 1.1);
    let door = Rect::from_center_size(rect.center(), vec2(h * 0.81, h));
    let w = h * 0.14;
    let panel = door.shrink(w);
    p.rect_filled(
        door.translate(vec2(4., 6.)),
        3,
        Color32::from_black_alpha(45),
    );
    p.rect_filled(door, 0, WOOD);
    grain(
        &p,
        door.left_top(),
        door.left_bottom(),
        vec2(door.width(), 0.),
    );
    p.rect_filled(panel, 0, Color32::from_black_alpha(28));
    p.text(
        panel.center(),
        Align2::CENTER_CENTER,
        tr!("bits.panel"),
        semibold(14.),
        EDGE,
    );
    for y in [door.top(), panel.bottom()] {
        let rail = Rect::from_min_size(pos2(panel.left(), y), vec2(panel.width(), w));
        p.rect_filled(rail, 0, RAIL);
        grain(&p, rail.left_top(), rail.right_top(), vec2(0., w));
        for x in [panel.left(), panel.right()] {
            p.line_segment(
                [pos2(x, y), pos2(x, y + w)],
                Stroke::new(
                    if cope(s) { 3.5 } else { 1. },
                    if cope(s) { RED } else { EDGE },
                ),
            );
        }
    }
    p.rect_stroke(door, 1, Stroke::new(1., EDGE), egui::StrokeKind::Inside);
    p.rect_stroke(
        panel,
        0,
        Stroke::new(7., Color32::from_black_alpha(32)),
        egui::StrokeKind::Inside,
    );
    p.rect_stroke(
        panel,
        0,
        Stroke::new(
            if cope(s) { 1. } else { 3.5 },
            if cope(s) { EDGE } else { RED },
        ),
        egui::StrokeKind::Outside,
    );
}

pub(super) fn draw(
    ui: &mut egui::Ui,
    nodes: &mut Vec<Node>,
    stock: f64,
    index: &mut usize,
    drag: &mut bool,
    lib: &Library,
    unit: UnitSettings,
) {
    let (rect, r) =
        ui.allocate_exact_size(vec2(ui.available_width(), 382.), Sense::click_and_drag());
    let p = ui.painter_at(rect);
    let colors = Palette::for_ui(ui);
    p.rect_filled(rect, 10, colors.canvas);
    let max_depth = nodes
        .iter()
        .map(|v| v.depth + v.bend.abs())
        .fold(0.022_f64, f64::max);
    let scale = ((rect.height() - 86.) / stock.max(0.001) as f32)
        .min((rect.width() - 120.) / max_depth as f32);
    let width = max_depth as f32 * scale;
    let height = stock as f32 * scale;
    let origin = rect.center() + vec2(width * 0.5 - 10., -height * 0.5);
    let map = |v: Node| origin + vec2(-v.depth as f32, v.height as f32) * scale;
    let area = Rect::from_min_size(origin - vec2(width, 0.), vec2(width, height));
    let imperial = matches!(
        unit.length,
        LengthUnit::Inches | LengthUnit::Feet | LengthUnit::Yards
    );
    let step = if imperial { 0.0254 / 16. } else { 0.001 };
    let cursor = |pos: Pos2| {
        let grid = if lib.snap { step } else { 0.00001 };
        let round = |x: f32| (f64::from(x / scale) / grid).round() * grid;
        Node::new(
            round(origin.x - pos.x).clamp(0., max_depth),
            round(pos.y - origin.y).clamp(0., stock),
        )
    };
    if (r.clicked() || r.secondary_clicked() || r.drag_started())
        && let Some(pos) = ui
            .input(|i| i.pointer.press_origin())
            .or(r.interact_pointer_pos())
    {
        let hit = nodes
            .iter()
            .enumerate()
            .filter(|(_, v)| map(**v).distance(pos) < 10.)
            .min_by(|(_, a), (_, b)| map(**a).distance(pos).total_cmp(&map(**b).distance(pos)));
        if let Some((i, _)) = hit {
            *index = i;
            *drag = r.drag_started();
            if r.secondary_clicked() && i > 0 && i + 1 < nodes.len() {
                nodes.remove(i);
                *index -= 1;
            }
        } else if (lib.tool != 0 || r.double_clicked())
            && !r.secondary_clicked()
            && nodes.len() < 64
            && area.contains(pos)
        {
            let mut node = cursor(pos);
            if node.height > 0. && node.height < stock {
                *index = nodes
                    .partition_point(|v| v.height <= node.height)
                    .clamp(1, nodes.len() - 1);
                if lib.tool == 2 {
                    node.bend = 0.001;
                }
                nodes.insert(*index, node);
            }
        }
    }
    if r.drag_stopped() || !r.dragged() {
        *drag = false;
    }
    if *drag
        && *index + 1 < nodes.len()
        && let Some(pos) = r.interact_pointer_pos()
    {
        let v = cursor(pos);
        let i = *index;
        nodes[i].depth = v.depth;
        if i > 0 {
            nodes[i].height = v.height.max(nodes[i - 1].height).min(nodes[i + 1].height);
        }
    }
    p.rect_filled(area, 0, WOOD);
    let mut path = vec![map(nodes[0])];
    for pair in nodes.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        path.extend(a.segment_to(b).map(|v| map(Node::new(v.x, v.y))));
    }
    spans(
        &p,
        &path,
        |v| pos2(origin.x, v.y),
        Color32::from_rgb(248, 185, 166),
    );
    let spacing = step as f32 * scale;
    let major = if imperial { 4 } else { 5 };
    for i in 0..=128 {
        let d = i as f32 * spacing;
        if d > height.max(width) {
            break;
        }
        let bold = i % major == 0;
        let line = Stroke::new(0.8, EDGE.gamma_multiply(if bold { 0.45 } else { 0.16 }));
        let number = format!("{}", if imperial { i as f64 / 16. } else { i as f64 });
        if d <= height {
            let y = origin.y + d;
            p.hline(area.x_range(), y, line);
            if bold {
                p.text(
                    pos2(area.left() - 8., y),
                    Align2::RIGHT_CENTER,
                    &number,
                    FontId::proportional(11.),
                    colors.muted,
                );
            }
        }
        if d <= width {
            let x = origin.x - d;
            p.vline(x, area.y_range(), line);
            if bold {
                p.text(
                    pos2(x, origin.y - 12.),
                    Align2::CENTER_CENTER,
                    &number,
                    FontId::proportional(11.),
                    colors.muted,
                );
            }
        }
    }
    p.add(Shape::line(path, Stroke::new(2.5, RED)));
    let v = map(nodes[*index]);
    p.extend(Shape::dashed_line(
        &[pos2(v.x, origin.y), v, pos2(origin.x + 8., v.y)],
        Stroke::new(1., RED),
        4.,
        3.,
    ));
    p.text(
        pos2(origin.x + 10., v.y),
        Align2::LEFT_CENTER,
        length(nodes[*index].height, unit),
        semibold(12.),
        colors.ink,
    );
    for (i, &node) in nodes.iter().enumerate() {
        let (radius, fill, edge) = if i == *index {
            (7., RED, Color32::WHITE)
        } else {
            (5., Color32::WHITE, RED)
        };
        p.circle(map(node), radius, fill, Stroke::new(2., edge));
    }
    p.text(
        rect.center_bottom() - vec2(0., 18.),
        Align2::CENTER_CENTER,
        format!(
            "←  {} · {}",
            tr!("bits.cut"),
            if imperial {
                LengthUnit::Inches.symbol()
            } else {
                LengthUnit::Millimeters.symbol()
            }
        ),
        semibold(12.),
        colors.muted,
    );
}
