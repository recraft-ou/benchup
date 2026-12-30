//! A dimensioned shop drawing. All annotations stay outside the CAM export.
use super::*;

#[derive(Default)]
pub(super) struct Drawing {
    id: String,
    pub(super) triangles: Vec<Vec<u32>>,
}

impl Drawing {
    // Triangulate concave boundaries only when switching parts. A failed fill
    // leaves the exact outline visible. The report draws a single body.
    pub(super) fn prepare(&mut self, part: &Part) {
        if self.id == part.id {
            return;
        }
        self.id.clone_from(&part.id);
        self.triangles = part
            .operations
            .iter()
            .map(|op| {
                if op.confirmed && op.circle.is_some() {
                    return vec![];
                }
                let points: Vec<_> = op.ring.iter().flat_map(|p| p.to_array()).collect();
                earcutr::earcut(&points, &[], 2)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|i| i as u32)
                    .collect()
            })
            .collect();
    }
}

pub(super) fn preview(
    ui: &mut egui::Ui,
    p: &Part,
    drawing: &mut Drawing,
    highlighted: Option<usize>,
    units: UnitSettings,
) {
    let ready = p.ready();
    let tint = status(ui, ready);
    let palette = Palette::for_ui(ui);
    ui.horizontal_wrapped(|ui| {
        ui.label(section_label(
            ui,
            &format!("{}   /   {}", tr!("cnc.title"), p.id),
        ));
        egui::Frame::new()
            .fill(tint.gamma_multiply(0.12))
            .corner_radius(8)
            .inner_margin(egui::Margin::symmetric(8, 3))
            .show(ui, |ui| {
                ui.label(
                    semibold_text(
                        if ready {
                            tr!("cnc.ready")
                        } else {
                            tr!("cnc.excluded")
                        },
                        text_size::SECONDARY,
                    )
                    .color(tint),
                );
            });
    });
    ui.text_label(semibold_text(
        if p.name.is_empty() { &p.id } else { &p.name },
        text_size::FIGURE,
    ));
    ui.horizontal_wrapped(|ui| {
        if let Some(material) = &p.material {
            ui.text_label(material);
            ui.text_weak("·");
        }
        ui.text_weak(dimensions(p.size, units));
    });
    ui.add_space(4.);
    if !ready {
        let mut issues = p.warnings.clone();
        if p.operations.iter().any(|op| !op.confirmed) {
            issues.push(tr!("cnc.pending").into());
        }
        if issues.is_empty() {
            issues.push(tr!("cnc.no_ops").into());
        }
        warning_card(ui, &issues.join("  ·  "), |ui| {
            ui.set_min_width(ui.available_width())
        });
        ui.add_space(4.);
    }
    if !p.operations.is_empty() {
        drawing.prepare(p);
        workshop_controls::report_card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(semibold_text(tr!("cnc.top"), text_size::BODY));
                ui.text_weak("·");
                ui.text_weak(tr!("cnc.offset"));
            });
            ui.separator();
            let width = ui.available_width();
            let height = (width * (p.size.y / p.size.x) as f32 + 110.).clamp(
                224.,
                (ui.ctx().content_rect().height() * 0.48).clamp(260., 540.),
            );
            let (bounds, _) = ui.allocate_exact_size(egui::vec2(width, height), Sense::hover());
            if ui.is_rect_visible(bounds) {
                plot(ui, bounds, p, drawing, highlighted, units);
            }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 14.;
                let mut shown = vec![];
                for op in &p.operations {
                    if shown.contains(&op.role) {
                        continue;
                    }
                    shown.push(op.role);
                    let c = role_color(ui, op.role);
                    // Wrap swatch and caption as a unit even with long translations.
                    let caption = ui.painter().layout_no_wrap(
                        op.role.label().into(),
                        FontId::proportional(text_size::SECONDARY),
                        palette.muted,
                    );
                    let size = egui::vec2(15. + caption.size().x, caption.size().y.max(20.));
                    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                    let start = r.left_center();
                    ui.painter().rect_filled(
                        Rect::from_center_size(start + egui::vec2(4.5, 0.), Vec2::splat(9.)),
                        2,
                        c,
                    );
                    ui.painter().galley(
                        start + egui::vec2(15., -caption.size().y / 2.),
                        caption,
                        palette.muted,
                    );
                }
            });
        });
    }
    ui.add_space(4.);
    workshop_controls::report_card(ui, |ui| {
        let mut table =
            InspectorTable::new(ui.available_width(), [Column::flex(1.), Column::flex(1.6)])
                .row_height(22.);
        let mut field = |key: &str, value: String| {
            table.row(ui, key, |column, cell| {
                if column == 0 {
                    cell.text_weak(key);
                } else {
                    right_value(cell, &value);
                }
            });
        };
        field(tr!("cnc.finished"), dimensions(p.size, units));
        if let Some(v) = p.stock_lwt {
            field(tr!("drawings.stock"), dimensions(DVec3::from_array(v), units));
        }
        if let Some(g) = p.grain_local {
            let i = g.abs().max_position();
            let value = if g[i].abs() > 0.99999 {
                ["X", "Y", "Z"][i].to_string()
            } else {
                format!("({}, {}, {})", component(g.x), component(g.y), component(g.z))
            };
            field(tr!("cnc.grain"), value);
        }
        if !p.angled_faces.is_empty() {
            ui.separator();
            ui.text_label(p.footprints(units));
            ui.text_weak(p.source_dimensions(units));
        }
    });
}

fn plot(ui: &egui::Ui, bounds: Rect, part: &Part, drawing: &Drawing, highlighted: Option<usize>, units: UnitSettings) {
    let painter = ui
        .painter()
        .with_clip_rect(ui.clip_rect().intersect(bounds));
    let palette = Palette::for_ui(ui);
    let ink = palette.ink;
    let dark = ui.visuals().dark_mode;
    let paper = Palette::sidebar_fill(ui);
    let board = if dark {
        Color32::from_rgb(72, 62, 48)
    } else {
        Color32::from_rgb(245, 235, 218)
    };
    let size = egui::vec2(part.size.x as f32, part.size.y as f32);
    let area = bounds.shrink2(egui::vec2(48., 43.));
    if !area.is_positive() || size.min_elem() <= 0. {
        return;
    }
    let scale = (area.width() / size.x).min(area.height() / size.y);
    let rect = Rect::from_center_size(area.center(), size * scale);
    let origin = rect.left_bottom();
    let pos = |p: DVec2| origin + egui::vec2(p.x as f32, -p.y as f32) * scale;
    dimension(
        &painter,
        rect.left_top(),
        rect.right_top(),
        &units.format_workshop_length(part.size.x / 1000.),
        palette.muted,
    );
    dimension(
        &painter,
        rect.left_bottom(),
        rect.left_top(),
        &units.format_workshop_length(part.size.y / 1000.),
        palette.muted,
    );
    for (i, op) in part.operations.iter().enumerate() {
        let color = role_color(ui, op.role);
        let focus = Some(i) == highlighted;
        let fill = match op.role {
            Role::Outer => board,
            Role::Inner | Role::DrillThrough => paper,
            _ => board.blend(color.gamma_multiply(0.24)),
        };
        let fill = if focus {
            fill.blend(color.gamma_multiply(0.20))
        } else {
            fill
        };
        let stroke = Stroke::new(if focus { 3. } else { 1.5 }, color);
        if let Some((c, d)) = op.circle
            && op.confirmed
        {
            painter.circle(pos(c), d as f32 * scale * 0.5, fill, stroke);
        } else {
            let points: Vec<_> = op.ring.iter().copied().map(pos).collect();
            let mut mesh = egui::Mesh::default();
            for &point in &points {
                mesh.colored_vertex(point, fill);
            }
            mesh.indices.clone_from(&drawing.triangles[i]);
            if !mesh.indices.is_empty() {
                painter.add(egui::Shape::mesh(mesh));
            }
            painter.add(egui::Shape::closed_line(points, stroke));
        }
    }
    for ring in part.angled_faces.iter().chain(&part.side_openings) {
        painter.add(egui::Shape::closed_line(
            ring.iter().map(|v| pos(v.truncate())).collect(),
            Stroke::new(2., palette.accent),
        ));
    }
    if part.operations.len() <= 30 {
        let mut labels = vec![];
        for (i, op) in part.operations.iter().enumerate() {
            if op.role == Role::Outer {
                continue;
            }
            let (lo, hi) = op.ring.iter().copied().fold(
                (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY)),
                |(lo, hi), v| (lo.min(v), hi.max(v)),
            );
            let r = Rect::from_two_pos(pos(lo), pos(hi));
            let Some((anchor, center, badge)) = callout(rect, r, &labels) else {
                continue;
            };
            labels.push(badge);
            let c = role_color(ui, op.role);
            painter.line_segment([center, anchor], Stroke::new(1., c));
            let focus = Some(i) == highlighted;
            painter.circle(
                center,
                9.,
                if focus { c } else { paper },
                Stroke::new(1., c),
            );
            painter.text(
                center,
                Align2::CENTER_CENTER,
                (i + 1).to_string(),
                semibold(text_size::TINY),
                if focus { paper } else { c },
            );
        }
    }
    painter.circle(origin, 3., paper, Stroke::new(2., ink));
    painter.text(
        origin + egui::vec2(0., 9.),
        Align2::CENTER_TOP,
        "0,0",
        medium(text_size::SMALL),
        palette.muted,
    );
}
fn dimension(painter: &egui::Painter, a: Pos2, b: Pos2, value: &str, color: Color32) {
    let along = (b - a).normalized();
    let outward = egui::vec2(along.y, -along.x);
    let offset = outward * 20.;
    let stroke = Stroke::new(1., color.gamma_multiply(0.68));
    for v in [a, b] {
        painter.line_segment([v + outward * 4., v + outward * 25.], stroke);
        let tick = (outward + along) * 3.;
        painter.line_segment([v + offset - tick, v + offset + tick], stroke);
    }
    painter.line_segment([a + offset, b + offset], stroke);
    let vertical = along.y != 0.;
    let center = a + (b - a) * 0.5 + outward * 32.;
    let galley = painter.layout_no_wrap(value.to_owned(), medium(text_size::SMALL), color);
    let position = if vertical {
        center + egui::vec2(-galley.size().y, galley.size().x) * 0.5
    } else {
        center - galley.size() * 0.5
    };
    let mut label = egui::epaint::TextShape::new(position, galley, color);
    if vertical {
        label.angle = -std::f32::consts::FRAC_PI_2;
    }
    painter.add(label);
}

// Keep the upper and left margins free for dimensions. Start with the
// nearest vertical edge, then try the opposite edge or the lower margin.
fn callout(board: Rect, feature: Rect, labels: &[Rect]) -> Option<(Pos2, Pos2, Rect)> {
    let x = feature.center().x;
    let bottom = feature.center_bottom();
    let top = feature.center_top();
    let mut inside = [
        (bottom, bottom + egui::vec2(0., 16.)),
        (top, top - egui::vec2(0., 16.)),
    ];
    if feature.center().y < board.center().y {
        inside.reverse();
    }
    let outside = egui::pos2(x.max(board.left() + 26.), board.bottom() + 17.);
    for (anchor, center) in inside.into_iter().chain([(bottom, outside)]) {
        let badge = Rect::from_center_size(center, Vec2::splat(23.));
        if (board.contains_rect(badge) || center == outside)
            && !labels.iter().any(|other| badge.intersects(*other))
        {
            return Some((anchor, center, badge));
        }
    }
    None
}

#[test]
fn cnc_callouts_clear_origin_and_outline_on_narrow_drawings() {
    let board = Rect::from_min_size(Pos2::ZERO, egui::vec2(242., 42.));
    let pocket = Rect::from_min_max(egui::pos2(6., 10.), egui::pos2(9., 32.));
    let (_, _, badge) = callout(board, pocket, &[]).unwrap();
    assert!(badge.left() > 12. && badge.top() > board.bottom());
    assert!(callout(board, pocket, &[badge]).is_none());
    let at_top = Rect::from_center_size(egui::pos2(110., 4.), Vec2::splat(6.));
    let (_, _, badge) = callout(board, at_top, &[]).unwrap();
    assert!(board.contains_rect(badge) && badge.top() > at_top.bottom());
}
