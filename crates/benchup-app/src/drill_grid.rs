//! Face-local drill patterns. Both the overlay and the cut use the same layout.
use super::*;
use crate::inspector_table::{Column, InspectorTable};
pub(super) use benchup_core::drill_grid::{Align, Axis, Grid, Layout, Line, MAX_COUNT};
use benchup_core::tr;

fn segment_width(ui: &egui::Ui, count: usize) -> f32 {
    (ui.available_width() - ui.spacing().item_spacing.x * (count - 1) as f32) / count as f32
}

pub(super) fn alignment_icon(ui: &egui::Ui, rect: Rect, align: Align, vertical: bool, ink: Color32) {
    let center = rect.center();
    let offset = match align {
        Align::Start => -1.,
        Align::Center => 0.,
        Align::End => 1.,
        Align::Pointer => {
            icons::rail_tool(
                ui.painter(),
                Rect::from_center_size(center, Vec2::splat(20.)),
                Tool::Select,
                ink,
            );
            return;
        }
    };
    // A guide and two bars distinguish edge alignment from centering.
    let point = |x, y| {
        center
            + if vertical {
                egui::vec2(y, x)
            } else {
                egui::vec2(x, y)
            }
    };
    let guide = offset * 7.;
    ui.painter()
        .line_segment([point(guide, -7.), point(guide, 7.)], Stroke::new(1.4, ink));
    for (y, half) in [(-3., 5.), (3., 3.)] {
        let x = offset * (4. - half);
        ui.painter().line_segment(
            [point(x - half, y), point(x + half, y)],
            Stroke::new(2.5, ink),
        );
    }
}

fn alignment(ui: &mut egui::Ui, value: &mut Align, vertical: bool) {
    let options = [
        (Align::Start, tr!("sidebar.start")),
        (Align::Center, tr!("drill.center")),
        (Align::End, tr!("sidebar.end")),
        (Align::Pointer, tr!("drill.pointer")),
    ];
    icon_choices(
        ui,
        "align",
        tr!("drill.align"),
        value,
        options,
        |ui, rect, choice, ink| alignment_icon(ui, rect, choice, vertical, ink),
    );
}

fn icon_choices<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    key: &'static str,
    title: &str,
    value: &mut T,
    options: [(T, &str); 4],
    paint: impl Fn(&egui::Ui, Rect, T, Color32),
) {
    let colors = ControlPalette::for_ui(ui);
    let width = ui.available_width();
    InspectorTable::new(width, [Column::fixed(width * 0.35), Column::flex(1.)]).row(
        ui,
        key,
        |column, ui| {
            if column == 0 {
                ui.text_weak(title);
                return;
            }
            workshop_controls::group(ui, |ui| {
                let width = segment_width(ui, options.len());
                for (choice, label) in options {
                    let selected = *value == choice;
                    let mut response = ui
                        .add_sized([width, 28.], egui::Button::new("").selected(selected))
                        .on_hover_text(label);
                    if response.clicked() && !selected {
                        *value = choice;
                        response.mark_changed();
                    }
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::RadioButton,
                            ui.is_enabled(),
                            *value == choice,
                            label,
                        )
                    });
                    let ink = if selected || response.hovered() {
                        colors.ink
                    } else {
                        colors.muted
                    };
                    paint(ui, response.rect, choice, ink);
                }
            });
        },
    );
}

fn line_controls(
    units: benchup_core::UnitSettings,
    line: &mut Line,
    ui: &mut egui::Ui,
    key: &'static str,
    label: &str,
    vertical: bool,
) {
    ui.push_id(key, |ui| {
        workshop_controls::group_heading(ui, label, None);
        // Keep Count in the same cell while dragging through one.
        InspectorTable::new(ui.available_width(), [Column::flex(1.); 2]).row(
            ui,
            "dimensions",
            |column, ui| {
                if column == 0 {
                    router::inspector_number(
                        ui,
                        "count",
                        tr!("time_estimates.count"),
                        egui::DragValue::new(&mut line.count).range(1..=MAX_COUNT),
                    );
                } else {
                    router::inspector_number(
                        ui,
                        "pitch",
                        tr!("grid_menu.spacing"),
                        router::size_input(&mut line.pitch, units),
                    );
                }
            },
        );
        alignment(ui, &mut line.align, vertical);
        if matches!(line.align, Align::Start | Align::End) {
            router::size_field(ui, units, "inset", tr!("drill.inset"), &mut line.inset);
        }
    });
}

fn axis_icon(ui: &egui::Ui, rect: Rect, axis: Axis, ink: Color32) {
    let center = rect.center();
    let line = |x, y, u, v| {
        ui.painter().line_segment(
            [center + egui::vec2(x, y), center + egui::vec2(u, v)],
            Stroke::new(1.7, ink),
        );
    };
    match axis {
        Axis::Longest => {
            line(-8., 0., 8., 0.);
            for sign in [-1., 1.] {
                line(sign * 8., -6., sign * 8., 6.);
                line(sign * 7., 0., sign * 4., -3.);
                line(sign * 7., 0., sign * 4., 3.);
            }
        }
        Axis::X => {
            line(-4.5, -6., 4.5, 6.);
            line(4.5, -6., -4.5, 6.);
        }
        Axis::Y => {
            line(-5., -6., 0., 0.);
            line(5., -6., 0., 0.);
            line(0., 0., 0., 6.);
        }
        Axis::Z => {
            line(-4.5, -6., 4.5, -6.);
            line(4.5, -6., -4.5, 6.);
            line(-4.5, 6., 4.5, 6.);
        }
    }
}

pub(super) fn controls(grid: &mut Grid, ui: &mut egui::Ui, editing: bool, units: benchup_core::UnitSettings) {
    workshop_controls::group(ui, |ui| {
        let width = segment_width(ui, 2);
        for (dynamic, label) in [(false, tr!("drill.manual")), (true, tr!("drill.dynamic"))] {
            if ui
                .add_sized(
                    [width, 28.],
                    egui::Button::new(label)
                        .selected(grid.dynamic == dynamic)
                        .wrap(),
                )
                .clicked()
            {
                grid.dynamic = dynamic;
            }
        }
    });
    if !editing {
        ui.text_weak(grid.hint());
    }
    if !grid.dynamic {
        return;
    }
    ui.separator();
    icon_choices(
        ui,
        "drill_axis",
        tr!("drill.axis"),
        &mut grid.axis,
        [
            (Axis::Longest, tr!("drill.longest")),
            (Axis::X, tr!("settings.x_axis")),
            (Axis::Y, tr!("settings.y_axis")),
            (Axis::Z, tr!("settings.z_axis")),
        ],
        axis_icon,
    );
    router::inspector_number(
        ui,
        "drill_angle",
        tr!("app.angle"),
        precision::angle_drag(&mut grid.angle, units).range(-180.0..=180.0),
    );
    ui.separator();
    line_controls(
        units,
        &mut grid.columns,
        ui,
        "drill_columns",
        tr!("drill.columns"),
        false,
    );
    ui.separator();
    line_controls(
        units,
        &mut grid.rows,
        ui,
        "drill_rows",
        tr!("fasteners.rows"),
        true,
    );
}
