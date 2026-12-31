//! Handle placement shared by the fitting dialog and Assembly inspector.
use super::*;
use HandleAxis::{Center, End, Start};
use drill_grid::Align;

fn orientation(ui: &mut egui::Ui, vertical: &mut bool) {
    let c = Palette::for_ui(ui);
    workshop_controls::group(ui, |ui| {
        let width = ((ui.available_width() - ui.spacing().item_spacing.x - 1.) * 0.5).floor();
        for (value, text) in [
            (false, tr!("drawings.horizontal")),
            (true, tr!("drawings.vertical")),
        ] {
            let selected = *vertical == value;
            let response = ui.add_sized([width, 28.], egui::Button::new(text).selected(selected));
            if response.clicked() {
                *vertical = value;
            }
            if width > 125. {
                let color = if selected { c.accent } else { c.muted };
                let at = response.rect.left_center() + vec2(15., 0.);
                let d = if value { vec2(0., 7.) } else { vec2(7., 0.) };
                ui.painter()
                    .line_segment([at - d, at + d], Stroke::new(2., color));
                for pt in [at - d, at + d] {
                    ui.painter().circle_filled(pt, 2.5, color);
                }
            }
        }
    });
}

fn limits(axis: HandleAxis, free: f64) -> std::ops::RangeInclusive<f64> {
    // The handle feet are 12 mm wide. Leave a full foot on the panel.
    let travel = (free - 6.).max(0.);
    match axis {
        Center(_) => -travel..=travel,
        _ => (free - travel).max(0.)..=(free + travel).max(0.),
    }
}

fn align_axis(ui: &mut egui::Ui, axis: &mut HandleAxis, free: f64, vertical: bool, flat: bool) {
    let c = Palette::for_ui(ui);
    let labels = match (vertical, flat) {
        (false, _) => [tr!("core.camera.left"), tr!("core.camera.right")],
        (true, true) => [tr!("core.camera.back"), tr!("core.camera.front")],
        _ => [tr!("core.camera.top"), tr!("core.camera.bottom")],
    };
    // The vertical dimension increases upward, opposite to screen Y.
    let gap = match *axis {
        Center(_) => 35f64.min(free * 0.5),
        Start(mm) | End(mm) => mm,
    };
    let range = limits(Start(0.), free);
    let gap = gap.clamp(*range.start(), *range.end());
    let mut edges = [Start(gap), End(gap)];
    if vertical {
        edges.reverse();
    }
    workshop_controls::group(ui, |ui| {
        // Reserve a pixel for rounding in fractional inspector columns.
        let width = ((ui.available_width() - 2. * ui.spacing().item_spacing.x - 1.) / 3.).floor();
        for (icon, target, label) in [
            (Align::Start, edges[0], labels[0]),
            (Align::Center, Center(0.), tr!("drill.center")),
            (Align::End, edges[1], labels[1]),
        ] {
            let selected = std::mem::discriminant(axis) == std::mem::discriminant(&target);
            let r = ui
                .add_sized([width, 28.], egui::Button::new("").selected(selected))
                .on_hover_text(label);
            r.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::RadioButton,
                    ui.is_enabled(),
                    selected,
                    label,
                )
            });
            drill_grid::alignment_icon(
                ui,
                r.rect,
                icon,
                vertical,
                if selected {
                    c.accent
                } else if r.hovered() {
                    c.ink
                } else {
                    c.muted
                },
            );
            if r.clicked() {
                *axis = target;
            }
        }
    });
}

/// Apply preferred edge insets to the available footprint of a new face.
/// Merely opening an existing fitting must not alter its dimensions.
pub(super) fn fit_to_face(f: &mut Fitting, b: Bounds) {
    let mut axes = f.handle_axes();
    for (axis, free) in axes.iter_mut().zip(f.handle_half_free(b)) {
        let range = limits(*axis, free);
        let mm = axis.distance_mut();
        *mm = mm.clamp(*range.start(), *range.end());
    }
    if axes != f.handle_axes() {
        f.handle_position = Some(axes);
    }
}

pub(super) fn initial_placement(m: &Model, f: &mut Fitting) {
    let part = f.part;
    let Some(b) = f.bounds(m, part) else { return };
    fit_to_face(f, b);
    // Start beside an existing pull instead of concealing
    // it with an identical preview and coincident bores.
    let free = f.handle_half_free(b);
    let axis = usize::from(!f.vertical);
    let mut pos = f.handle_displacement(b);
    let clear = |p: [f64; 2]| {
        m.fittings
            .values()
            .filter(|v| v.kind == Pull && v.part == part && v.front == f.front)
            .all(|v| {
                let other = v.handle_displacement(b);
                let space = v.handle_half_free(b);
                let dims = b.hi - b.lo;
                [dims.x, dims.z]
                    .into_iter()
                    .enumerate()
                    .any(|(i, d)| (other[i] - p[i]).abs() >= d * 1000. - free[i] - space[i] + 24.)
            })
    };
    if !clear(pos) {
        for fraction in [-0.5, 0.5, -0.85, 0.85] {
            pos[axis] = (fraction * (free[axis] - 6.).max(0.)).round();
            if clear(pos) {
                f.handle_position = Some(pos.map(HandleAxis::Center));
                break;
            }
        }
    }
}

pub(super) fn controls(ui: &mut egui::Ui, m: &Model, f: &mut Fitting) {
    let Some(b) = f.bounds(m, f.part) else { return };
    let mut axes = f.handle_axes();
    let old = (f.vertical, f.spacing);
    if !f.knob {
        orientation(ui, &mut f.vertical);
        number(
            ui,
            tr!("grid_menu.spacing"),
            &mut f.spacing,
            16.,
            2000.,
            " mm",
        );
    }
    if old != (f.vertical, f.spacing) {
        // Keep the original anchors when rotating a legacy pull.
        f.handle_position = Some(axes);
        fit_to_face(f, b);
        axes = f.handle_axes();
    }
    let free = f.handle_half_free(b);
    let flat = f.horizontal_mount();
    let width = ui.available_width();
    let mut table = InspectorTable::new(
        width,
        [Column::flex(1.12), Column::flex(1.23), Column::flex(1.05)],
    )
    .cell_padding(0.)
    .centered();
    for (i, axis) in axes.iter_mut().enumerate() {
        let label = if i == 0 {
            tr!("app.width")
        } else if flat {
            tr!("router.depth")
        } else {
            tr!("app.height")
        };
        table.row(ui, ("handle_axis", i), |column, ui| match column {
            0 => {
                ui.text_weak(label);
            }
            1 => align_axis(ui, axis, free[i], i == 1, flat),
            _ => {
                let range = limits(*axis, free[i]);
                let value = axis.distance_mut();
                ui.add(
                    egui::DragValue::new(value)
                        .range(range)
                        .clamp_existing_to_range(false)
                        .speed(0.5)
                        .max_decimals(2)
                        .suffix(" mm"),
                );
            }
        });
    }
    if axes != f.handle_axes() {
        f.handle_position = Some(axes);
    }
    ui.text_weak(tr!("assembly.handle_reference"));
}

pub(super) fn placement(ui: &mut egui::Ui, m: &Model, f: &mut Fitting) {
    let Some(b) = f.bounds(m, f.part) else {
        return;
    };
    if !f.knob {
        let old = f.vertical;
        orientation(ui, &mut f.vertical);
        if old != f.vertical {
            fit_to_face(f, b);
        }
    }
    let [x, y] = f.handle_displacement(b);
    let dims = b.hi - b.lo;
    let half = [dims.x * 500., dims.z * 500.];
    let free = f.handle_half_free(b);
    let mut values = [half[0] + x, half[1] - y];
    let mut table = InspectorTable::new(
        ui.available_width(),
        [Column::flex(0.58), Column::flex(1.42)],
    )
    .centered();
    let mut changed = false;
    for i in 0..2 {
        let lo = half[i] - (free[i] - 6.).max(0.);
        let hi = 2. * half[i] - lo;
        let label = if i == 0 {
            tr!("core.camera.left")
        } else {
            super::list::vertical_edge(f)
        };
        table.field(ui, ("handle_center", i), label, |ui| {
            ui.spacing_mut().slider_width = (ui.available_width() - 77.).max(28.);
            let response = ui.control_slider(
                egui::Slider::new(&mut values[i], lo..=hi)
                    .step_by(0.5)
                    .max_decimals(1)
                    .suffix(" mm"),
            );
            changed |= response.changed();
            response
        });
    }
    if changed {
        f.handle_position = Some([Center(values[0] - half[0]), Center(half[1] - values[1])]);
    }
    draw_diagram(ui, m, f, true, 212.);
    if action(ui, tr!("assembly.center_on"), false) {
        f.handle_position = Some([Center(0.); 2]);
    }
}

fn dragged_axes(free: [f64; 2], offset: Vec2, scale: Vec2) -> [HandleAxis; 2] {
    std::array::from_fn(|i| {
        let px = offset[i];
        let mm = if px.abs() <= 4. {
            0.
        } else {
            (px / scale[i]) as f64
        };
        let travel = (free[i] - 6.).max(0.);
        Center(((mm * 2.).round() * 0.5).clamp(-travel, travel))
    })
}

/// A face-on map keeps both axes accessible even with the camera edge-on.
/// The narrow dimension is enlarged on thin edges to keep a usable hit area.
pub(super) fn diagram(ui: &mut egui::Ui, m: &Model, f: &mut Fitting) {
    draw_diagram(ui, m, f, true, 158.);
}
pub(super) fn diagram_readonly(ui: &mut egui::Ui, m: &Model, f: &Fitting) {
    draw_diagram(ui, m, &mut f.clone(), false, 212.);
}
fn draw_diagram(ui: &mut egui::Ui, m: &Model, f: &mut Fitting, edit: bool, height: f32) {
    let Some(b) = f.bounds(m, f.part) else { return };
    let c = Palette::for_ui(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let p = ui.painter_at(rect);
    panel(&p, rect, Surfaces::for_ui(ui).report, c.border, 9);
    txt(
        &p,
        rect.left_top() + vec2(12., 16.),
        Align2::LEFT_CENTER,
        if edit {
            tr!("assembly.handle_drag")
        } else {
            wizard::face_name(f.front)
        },
        12.,
        c.ink,
    );
    let dims = vec2((b.hi.x - b.lo.x) as f32, (b.hi.z - b.lo.z) as f32) * 1000.;
    if dims.min_elem() <= 0. {
        return;
    }
    let available = Rect::from_min_max(rect.min + vec2(18., 47.), rect.max - vec2(18., 22.));
    let size = (dims * (available.size() / dims).min_elem())
        .max(vec2(100., 45.))
        .min(available.size());
    let board = Rect::from_center_size(available.center(), size);
    let scale = vec2(size.x / dims.x, -size.y / dims.y);
    let [x, y] = f.handle_displacement(b);
    let center = board.center() + vec2(x as f32, y as f32) * scale;
    let axis = if f.vertical {
        vec2(0., 1.)
    } else {
        vec2(1., 0.)
    };
    let half = if f.knob {
        Vec2::ZERO
    } else {
        axis * scale.abs() * (f.spacing as f32 * 0.5)
    };
    if edit {
        let response = ui.interact(
            board.expand(5.),
            ui.scope_id().with("move_handle"),
            Sense::click_and_drag(),
        );
        let over_bar = |pos| {
            Rect::from_two_pos(center - half, center + half)
                .expand(8.)
                .contains(pos)
        };
        let cursor = if response.dragged() {
            egui::CursorIcon::Grabbing
        } else if response.hover_pos().is_some_and(over_bar) {
            egui::CursorIcon::Grab
        } else {
            egui::CursorIcon::Crosshair
        };
        let response = response.on_hover_and_drag_cursor(cursor);
        let grab = response.id.with("grab");
        if response.drag_started() {
            let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(center);
            let delta = if over_bar(origin) {
                origin - center
            } else {
                Vec2::ZERO
            };
            ui.data_mut(|d| d.insert_temp(grab, delta));
        }
        if (response.clicked() || response.dragged())
            && let Some(pos) = response.interact_pointer_pos()
        {
            let delta = if response.dragged() {
                ui.data(|d| d.get_temp::<Vec2>(grab)).unwrap_or_default()
            } else {
                Vec2::ZERO
            };
            f.handle_position = Some(dragged_axes(
                f.handle_half_free(b),
                pos - delta - board.center(),
                scale,
            ));
            ui.ctx().request_repaint();
        }
    }
    let labels = if f.horizontal_mount() {
        [tr!("core.camera.back"), tr!("core.camera.front")]
    } else {
        [tr!("core.camera.top"), tr!("core.camera.bottom")]
    };
    txt(
        &p,
        board.center_top() - vec2(0., 10.),
        Align2::CENTER_CENTER,
        labels[0],
        11.,
        c.muted,
    );
    txt(
        &p,
        board.center_bottom() + vec2(0., 10.),
        Align2::CENTER_CENTER,
        labels[1],
        11.,
        c.muted,
    );
    panel(
        &p,
        board,
        Color32::from_rgb(222, 181, 130),
        Color32::from_rgb(159, 113, 75),
        3,
    );
    let p = p.with_clip_rect(board.intersect(p.clip_rect()));
    for (i, points) in [
        [board.center_top(), board.center_bottom()],
        [board.left_center(), board.right_center()],
    ]
    .into_iter()
    .enumerate()
    {
        let color = if (center[i] - board.center()[i]).abs() < 0.1 {
            Color32::from_rgb(158, 63, 34)
        } else {
            Color32::from_black_alpha(74)
        };
        p.extend(egui::Shape::dashed_line(
            &points,
            Stroke::new(1., color),
            4.,
            3.,
        ));
    }
    let ink = Color32::from_rgb(51, 45, 42);
    if f.knob {
        p.rect_filled(
            Rect::from_center_size(center, vec2(16., 16.)),
            2,
            Color32::from_rgb(163, 109, 48),
        );
    } else {
        p.line_segment([center - half, center + half], Stroke::new(6., ink));
    }
    for at in [center - half, center + half] {
        p.circle(at, 4.5, ink, Stroke::new(1.5, c.accent));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_drag_snaps_each_axis_and_keeps_feet_on_face() {
        let scale = vec2(0.5, -0.5);
        let free = [86., 100.];
        assert_eq!(
            dragged_axes(free, vec2(3., -17.), scale),
            [Center(0.), Center(34.)]
        );
        assert_eq!(
            dragged_axes(free, vec2(11., 2.), scale),
            [Center(22.), Center(0.)]
        );
        assert_eq!(
            dragged_axes(free, vec2(-140., 180.), scale),
            [Center(-80.), Center(-94.)]
        );
    }

    #[test]
    fn handle_offsets_fit_when_switching_to_a_thin_face() {
        let m = crate::project_files::decode(include_bytes!("../../../../assets/start/box.bup"))
            .unwrap()
            .model;
        let mut f = Options::default().fitting(346, Pull);
        f.handle_position = Some([Start(25.), Center(-52.)]);
        let b = f.bounds(&m, 346).unwrap();
        fit_to_face(&mut f, b);
        let [x, y] = f.handle_displacement(b);
        assert!((x + 61.).abs() < 1e-6);
        assert!((y.abs() + 6. - (b.hi.z - b.lo.z) * 500.).abs() < 1e-6);
    }

    #[test]
    fn handle_alignment_keeps_edge_insets_for_both_orientations_and_drills() {
        let mut m =
            crate::project_files::decode(include_bytes!("../../../../assets/start/box.bup"))
                .unwrap()
                .model;
        let mut f = Options::default().fitting(346, Pull);
        let board = f.bounds(&m, 346).unwrap();
        let mut owner = None;
        for (front, vertical) in [
            (Fitting::TOP, false),
            (Fitting::TOP, true),
            (Fitting::BOTTOM, true),
            (Fitting::BOTTOM, false),
        ] {
            f.front = front;
            f.vertical = vertical;
            f.handle_position = Some([End(27.), Start(21.)]);
            let key = m.set_fitting(owner, Some(f.clone())).unwrap();
            owner = Some(key);
            let drills = m.drills();
            assert_eq!(drills.len(), 2);
            let right = drills
                .values()
                .map(|d| board.hi.x - d.center.x)
                .fold(f64::INFINITY, f64::min);
            let near = drills
                .values()
                .map(|d| d.center.y - board.lo.y)
                .fold(f64::INFINITY, f64::min);
            assert!((right - 0.027).abs() < 1e-8);
            assert!((near - 0.021).abs() < 1e-8);
            let expected_z = if front == Fitting::TOP {
                board.hi.z
            } else {
                board.lo.z
            };
            for drill in drills.values() {
                assert!((drill.center.z - expected_z).abs() < 1e-8);
            }
            let roundtrip: Model =
                serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
            roundtrip.validate().unwrap();
            assert_eq!(roundtrip.fittings[&key].handle_position, f.handle_position);
        }
        f.handle_position = Some([Center(22.), Center(-16.)]);
        m.set_fitting(owner, Some(f)).unwrap();
        let mid = m.drills().values().map(|d| d.center).sum::<DVec3>() * 0.5;
        assert!((mid.x - board.center().x - 0.022).abs() < 1e-8);
        assert!((mid.y - board.center().y + 0.016).abs() < 1e-8);
    }

    #[test]
    fn legacy_handle_dimensions_remain_intact_without_new_alignment_fields() {
        let f: Fitting = serde_json::from_str(
            r#"{"kind":"Pull","vertical":true,"right":true,"offset":48,"rise":-12}"#,
        )
        .unwrap();
        assert_eq!(f.handle_axes(), [End(48.), Center(-12.)]);
        let mut f = f;
        f.vertical = false;
        assert_eq!(f.handle_axes(), [Center(0.), Center(-12.)]);
        let options = Options {
            handle_alignment: [Start(16.), Center(0.)],
            vertical: true,
            ..Default::default()
        };
        assert_eq!(
            options.fitting(346, Pull).handle_axes(),
            options.handle_alignment
        );
        assert!(options.fitting(346, Slide).handle_position.is_none());
    }
}
