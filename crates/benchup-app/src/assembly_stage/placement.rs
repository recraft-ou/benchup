//! The dialog and the docked inspector edit the same fitting fields and maps.
//! Only the dialog needs its own 3D viewport.
use super::*;

pub(super) fn inspector(ui: &mut egui::Ui, m: &Model, a: &mut State) {
    let before = a.draft.clone();
    diagram(ui, m, &mut a.draft);
    fields(ui, m, &mut a.draft);
    if before != a.draft {
        a.error = None;
        a.playing = false;
        ui.ctx().request_repaint();
    }
}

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
                let width = ui.available_width();
                let stacked = width < 102.;
                let (r, response) = hit(ui, vec2(width, if stacked { 50. } else { 34. }), label);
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
                    Rect::from_center_size(
                        if stacked {
                            r.center_top() + vec2(0., 16.)
                        } else {
                            r.left_center() + vec2(20., 0.)
                        },
                        vec2(24., 22.),
                    ),
                    wall,
                    None,
                    ink,
                    c.muted,
                );
                txt(
                    &p,
                    if stacked {
                        r.center_bottom() - vec2(0., 12.)
                    } else {
                        r.left_center() + vec2(39., 0.)
                    },
                    if stacked {
                        Align2::CENTER_CENTER
                    } else {
                        Align2::LEFT_CENTER
                    },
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

pub(super) fn fields(ui: &mut egui::Ui, m: &Model, f: &mut Fitting) {
    ui.spacing_mut().item_spacing.x = 6.;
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
    if f.lid {
        ui.text_weak(format!(
            "{} · {}",
            tr!("assembly.support"),
            panels::panel_name(f.front)
        ));
    }
}

pub(super) fn pricing(ui: &mut egui::Ui, f: &mut Fitting, curr: &str) {
    ui.separator();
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

pub(super) fn diagram(ui: &mut egui::Ui, m: &Model, f: &mut Fitting) {
    if f.kind == Pull {
        return handle::diagram(ui, m, f);
    }
    let Some(b) = f.bounds(m, f.part) else { return };
    if f.lid {
        return lid_map(ui, f, b);
    }
    let c = Palette::for_ui(ui);
    let len = match f.kind {
        Hinge => (b.hi.z - b.lo.z) * 1000.,
        Slide => f.size(),
        _ => (b.hi.y - b.lo.y) * 1000.,
    };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 88.), Sense::hover());
    let p = ui.painter_at(r);
    panel(&p, r, Surfaces::for_ui(ui).report, c.border, 8);
    let board = Rect::from_min_max(r.min + vec2(21., 40.), r.max - vec2(21., 15.));
    move_ends(ui, f, b, board, len);
    let (l, h, n) = match f.kind {
        Hinge => (f.top, f.bottom, f.count),
        Slide => (f.offset, f.offset, 3),
        _ => (f.offset, f.offset, 2),
    };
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

fn lid_map(ui: &mut egui::Ui, f: &mut Fitting, body: Bounds) {
    let span = (body.hi.x - body.lo.x) * 1000.;
    let c = Palette::for_ui(ui);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 100.), Sense::hover());
    let p = ui.painter_at(r);
    panel(&p, r, Surfaces::for_ui(ui).report, c.border, 8);
    let board = r.shrink2(vec2(20., 35.));
    move_ends(ui, f, body, board, span);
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

// Drag an end marker, preserving the opposite inset for a door and the
// symmetric drilling pattern on lids, slide rails and shelf supports.
fn move_ends(ui: &mut egui::Ui, f: &mut Fitting, b: Bounds, board: Rect, span: f64) {
    if span <= 0. || board.width() <= 0. {
        return;
    }
    let door = f.kind == Hinge && !f.lid;
    let offsets = if door {
        [f.top, f.bottom]
    } else {
        [f.offset; 2]
    };
    for (i, inset) in offsets.into_iter().enumerate() {
        let sign = if i == 0 { 1. } else { -1. };
        let edge = if i == 0 { board.left() } else { board.right() };
        let x = edge + (sign * inset / span) as f32 * board.width();
        let hit = Rect::from_center_size(pos2(x, board.center().y), vec2(22., board.height()));
        let response = ui
            .interact(
                hit.intersect(board.expand(6.)),
                ui.scope_id().with(("placement_end", i)),
                Sense::drag(),
            )
            .on_hover_and_drag_cursor(egui::CursorIcon::ResizeHorizontal);
        if response.dragged() {
            let distance = inset + sign * span * f64::from(response.drag_delta().x / board.width());
            set_end(f, b, span, i, distance);
        }
    }
}

fn set_end(f: &mut Fitting, b: Bounds, span: f64, i: usize, distance: f64) {
    if f.kind == Hinge && !f.lid {
        // Leave room for the 55 mm pitch of each door hinge.
        let pitch = 55. * f64::from(f.count.saturating_sub(1));
        let max = (span - [f.bottom, f.top][i] - pitch).clamp(28., 3000.);
        let value = if i == 0 { &mut f.top } else { &mut f.bottom };
        *value = distance.clamp(28., max);
    } else if f.lid {
        f.offset = distance.clamp(f.min_lid_offset(), f.max_lid_offset(b));
    } else {
        f.offset = distance.clamp(4., (span * 0.5 - 1.).clamp(4., 2000.));
    }
}

// Both the face map and the viewport use the same offsets and limits.
// Delta is in millimetres in the fitting's own frame.
pub(in crate::app::assembly_stage) fn move_hardware(
    f: &mut Fitting,
    b: Bounds,
    center: DVec3,
    delta: DVec3,
    scale: Vec2,
) {
    let span = (b.hi - b.lo) * 1000.;
    match f.kind {
        Pull => {
            let [x, y] = f.handle_displacement(b);
            let up = if f.front == Fitting::BOTTOM {
                -delta.z
            } else {
                delta.z
            };
            let offset = vec2((x + delta.x) as f32, (y + up) as f32);
            f.handle_position = Some(handle::dragged_axes(
                f.handle_half_free(b),
                offset * scale,
                scale,
            ));
        }
        Hinge if f.lid => {
            // For an evenly spaced pattern an inner hinge travels less than an end hinge.
            let index = f
                .lid_centers(b)
                .enumerate()
                .min_by(|(_, x), (_, y)| (x - center.x).abs().total_cmp(&(y - center.x).abs()))
                .map_or(0, |(i, _)| i);
            let ratio = 1. - 2. * index as f64 / f64::from(f.count - 1);
            if ratio.abs() > 1e-6 {
                set_end(f, b, span.x, 0, (f.offset + delta.x / ratio).round());
            }
        }
        Hinge => {
            let bottom = (center.z - b.lo.z) * 1000.;
            if (bottom - f.bottom).abs() < 0.01 {
                set_end(f, b, span.z, 1, (f.bottom + delta.z).round());
            } else if (span.z - bottom - f.top).abs() < 0.01 {
                set_end(f, b, span.z, 0, (f.top - delta.z).round());
            } else {
                let shift = delta
                    .z
                    .round()
                    .clamp((28. - f.bottom).min(0.), (f.top - 28.).max(0.));
                f.top -= shift;
                f.bottom += shift;
            }
        }
        Pins => {
            let dy = if center.y < b.center().y {
                delta.y
            } else {
                -delta.y
            };
            set_end(f, b, span.y, 0, (f.offset + dy).round());
        }
        Slide => f.rise = (f.rise + delta.z).round().clamp(-3000., 3000.),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_position_respects_mount_axes_and_matching_insets() {
        let b = Bounds {
            lo: DVec3::ZERO,
            hi: DVec3::splat(0.3),
        };
        let drag = |f: &mut Fitting, center| {
            move_hardware(f, b, center, DVec3::new(12., 18., 24.), Vec2::splat(1.));
        };
        let mut f = Fitting {
            kind: Hinge,
            top: 55.,
            bottom: 45.,
            count: 2,
            offset: 45.,
            ..Default::default()
        };
        drag(&mut f, DVec3::Z * 0.045);
        assert_eq!((f.top, f.bottom), (55., 69.));
        f.lid = true;
        drag(&mut f, DVec3::X * 0.045);
        assert_eq!(f.offset, 57.);
        drag(&mut f, DVec3::X * 0.243);
        assert_eq!(f.offset, 45.);
        f.lid = false;
        f.kind = Pins;
        drag(&mut f, DVec3::Y * 0.255);
        assert_eq!(f.offset, 27.);
        f.kind = Slide;
        f.rise = 10.;
        drag(&mut f, b.center());
        assert_eq!((f.rise, f.offset), (34., 27.));
        f.kind = Pull;
        f.front = Fitting::BOTTOM;
        f.handle_position = Some([HandleAxis::Center(0.); 2]);
        drag(&mut f, b.center());
        assert_eq!(f.handle_displacement(b), [12., -24.]);
    }

    #[test]
    fn placement_end_drag_keeps_door_offsets_independent_and_lid_hinges_symmetric() {
        let board = Rect::from_min_size(pos2(40., 30.), vec2(300., 30.));
        let bounds = Bounds {
            lo: DVec3::ZERO,
            hi: DVec3::splat(0.3),
        };
        for lid in [false, true] {
            let mut f = Fitting {
                lid,
                top: 45.,
                bottom: 55.,
                offset: 45.,
                count: 2,
                ..Default::default()
            };
            let ctx = egui::Context::default();
            let mut frame = |events| {
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                ctx.run_ui(input, |ui| move_ends(ui, &mut f, bounds, board, 300.))
                    .textures_delta
                    .clear();
            };
            let from = board.left_center() + vec2(45., 0.);
            let to = from + vec2(20., 0.);
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            };
            frame(vec![]);
            frame(vec![egui::Event::PointerMoved(from), button(from, true)]);
            frame(vec![egui::Event::PointerMoved(to)]);
            frame(vec![button(to, false)]);
            if lid {
                assert!((f.offset - 65.).abs() < 1e-4);
                let centers: Vec<_> = f.lid_centers(bounds).collect();
                assert!((centers[0] + centers[1] - 0.3).abs() < 1e-8);
            } else {
                assert!((f.top - 65.).abs() < 1e-4);
                assert_eq!(f.bottom, 55.);
            }
        }
    }
}
