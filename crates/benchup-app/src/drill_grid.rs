//! Face-local drill patterns. Both the overlay and the cut use the same layout.
use super::*;
use crate::inspector_table::inspector_field;
use benchup_core::{faces::Plane, tr};
use serde::{Deserialize, Serialize};

// Bound the transient overlay and the number of new 32-sided bores per edit.
const MAX_COUNT: usize = 12;

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
pub(super) enum Axis {
    #[default]
    Longest,
    X,
    Y,
    Z,
}

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
pub(super) enum Align {
    Start,
    #[default]
    Center,
    End,
    Pointer,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Line {
    pub count: usize,
    pub pitch: f64,
    pub align: Align,
    pub inset: f64,
}

impl Default for Line {
    fn default() -> Self {
        Self {
            count: 2,
            pitch: 0.032,
            align: Align::Center,
            inset: 0.016,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Grid {
    pub dynamic: bool,
    pub axis: Axis,
    pub angle: f64,
    pub columns: Line,
    pub rows: Line,
}

impl Line {
    fn first(self, min: f64, max: f64, pointer: f64) -> f64 {
        let span = (self.count - 1) as f64 * self.pitch;
        match self.align {
            Align::Start => min + self.inset,
            Align::Center => (min + max - span) * 0.5,
            Align::End => max - self.inset - span,
            Align::Pointer => pointer - span * 0.5,
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui, key: &'static str, label: &str) {
        ui.push_id(key, |ui| {
            workshop_controls::group_heading(ui, label, None);
            inspector_field(ui, "count", tr!("time_estimates.count"), |ui| {
                ui.add(egui::DragValue::new(&mut self.count).range(1..=MAX_COUNT))
            });
            if self.count > 1 {
                router::size_field(ui, "pitch", tr!("grid_menu.spacing"), &mut self.pitch);
            }
            choice(
                ui,
                "align",
                tr!("drill.align"),
                &mut self.align,
                &[
                    (Align::Center, tr!("drill.center")),
                    (Align::Start, tr!("sidebar.start")),
                    (Align::End, tr!("sidebar.end")),
                    (Align::Pointer, tr!("drill.pointer")),
                ],
            );
            if matches!(self.align, Align::Start | Align::End) {
                router::size_field(ui, "inset", tr!("drill.inset"), &mut self.inset);
            }
        });
    }
}

fn choice<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    key: &'static str,
    label: &str,
    value: &mut T,
    items: &[(T, &str)],
) {
    inspector_field(ui, key, label, |ui| {
        let text = items.iter().find(|(item, _)| item == value).unwrap().1;
        crate::theme::select_box(key)
            .width(ui.available_width())
            .selected_text(text)
            .show_ui(ui, |ui| {
                for &(item, name) in items {
                    ui.selectable_value(value, item, name);
                }
            })
            .response
    });
}

impl Grid {
    pub(super) fn sanitize(&mut self) {
        let range = benchup_core::router::Settings::SIZE;
        for line in [&mut self.columns, &mut self.rows] {
            line.count = line.count.clamp(1, MAX_COUNT);
            if !range.contains(&line.pitch) {
                line.pitch = Line::default().pitch;
            }
            if !range.contains(&line.inset) {
                line.inset = Line::default().inset;
            }
        }
        if !(-180.0..=180.0).contains(&self.angle) {
            self.angle = 0.;
        }
    }

    pub(super) fn hint(&self) -> &'static str {
        if self.dynamic {
            tr!("drill.grid_hint")
        } else {
            tr!("drill.hint")
        }
    }

    pub(super) fn controls(&mut self, ui: &mut egui::Ui) {
        workshop_controls::group(ui, |ui| {
            ui.selectable_value(&mut self.dynamic, false, tr!("drill.manual"));
            ui.selectable_value(&mut self.dynamic, true, tr!("drill.dynamic"));
        });
        ui.text_weak(self.hint());
        if !self.dynamic {
            return;
        }
        ui.separator();
        choice(
            ui,
            "drill_axis",
            tr!("drill.axis"),
            &mut self.axis,
            &[
                (Axis::Longest, tr!("drill.longest")),
                (Axis::X, tr!("settings.x_axis")),
                (Axis::Y, tr!("settings.y_axis")),
                (Axis::Z, tr!("settings.z_axis")),
            ],
        );
        inspector_field(ui, "drill_angle", tr!("app.angle"), |ui| {
            ui.add(
                egui::DragValue::new(&mut self.angle)
                    .range(-180.0..=180.0)
                    .suffix(tr!("joinery.degree_symbol")),
            )
        });
        ui.separator();
        self.columns
            .controls(ui, "drill_columns", tr!("drill.columns"));
        ui.separator();
        self.rows.controls(ui, "drill_rows", tr!("fasteners.rows"));
    }

    pub(super) fn layout(self, model: &Model, face: u64, plane: Plane, pointer: DVec3) -> Layout {
        if !self.dynamic {
            return Layout {
                first: pointer,
                steps: [DVec3::ZERO; 2],
                counts: [1, 1],
            };
        }
        let ring = &model.faces[&face].vertices;
        let vertex = |id: &u64| model.vertices[id].position;
        let normal = positive(plane.normal);
        let world = match self.axis {
            Axis::Longest => DVec3::ZERO,
            Axis::X => DVec3::X,
            Axis::Y => DVec3::Y,
            Axis::Z => DVec3::Z,
        };
        let projected = world - normal * normal.dot(world);
        // A world axis perpendicular to the face has no projected direction.
        let u = if projected.length_squared() > 1e-12 {
            projected.normalize()
        } else {
            let mut edge = DVec3::ZERO;
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let candidate = vertex(b) - vertex(a);
                if candidate.length_squared() > edge.length_squared() {
                    edge = candidate;
                }
            }
            positive(edge.normalize())
        };
        let v = normal.cross(u);
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let axes = [u * cos + v * sin, v * cos - u * sin];
        let mut first = plane.origin;
        for (line, axis) in [self.columns, self.rows].into_iter().zip(axes) {
            let project = |point: DVec3| (point - plane.origin).dot(axis);
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for id in ring {
                let d = project(vertex(id));
                lo = lo.min(d);
                hi = hi.max(d);
            }
            first += axis * line.first(lo, hi, project(pointer));
        }
        Layout {
            first,
            steps: [axes[0] * self.columns.pitch, axes[1] * self.rows.pitch],
            counts: [self.columns.count, self.rows.count],
        }
    }
}

// Give start/end a stable meaning even when the face winding is reversed.
fn positive(axis: DVec3) -> DVec3 {
    axis * axis[axis.abs().max_position()].signum()
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Layout {
    first: DVec3,
    steps: [DVec3; 2],
    counts: [usize; 2],
}

impl Layout {
    pub(super) fn centers(self) -> impl Iterator<Item = DVec3> {
        (0..self.counts[1]).flat_map(move |r| {
            (0..self.counts[0])
                .map(move |c| self.first + self.steps[0] * c as f64 + self.steps[1] * r as f64)
        })
    }
}
