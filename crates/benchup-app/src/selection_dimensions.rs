//! Foreground, world-axis dimensions for the Design selection.
use super::*;
use benchup_core::{CameraView, DisplaySettings, UnitSettings};

const OFFSET_POINTS: f64 = 64.;

#[derive(Default)]
pub(super) struct Cache {
    key: Option<(u64, u64, bool, bool)>,
    selected: BTreeSet<u64>,
    bounds: Option<(DVec3, DVec3)>,
}

impl Cache {
    pub(super) fn bounds(
        &mut self,
        model: &Model,
        revision: u64,
        selected: &BTreeSet<u64>,
        entities: &renderer::EntityCache,
        display: &DisplaySettings,
    ) -> Option<(DVec3, DVec3)> {
        let key = (
            revision,
            entities.revision(),
            display.hidden_geometry,
            display.hidden_objects,
        );
        if self.key != Some(key) || &self.selected != selected {
            self.key = Some(key);
            self.selected.clone_from(selected);
            let visible = selected
                .iter()
                .copied()
                .filter(|id| entities.get(*id).displayed(display))
                .collect();
            let mut points = model
                .selection_vertices(&visible)
                .into_iter()
                .map(|vertex| model.vertices[&vertex].position);
            self.bounds = points.next().map(|first| {
                points.fold((first, first), |(low, high), point| {
                    (low.min(point), high.max(point))
                })
            });
        }
        self.bounds
    }
}

/// Produce one candidate per box edge and outward axis perpendicular to the measured axis.
fn spans([low, high]: [DVec3; 2], axis: usize, padding: f64) -> impl Iterator<Item = [DVec3; 4]> {
    (0..3)
        .filter(move |&offset_axis| offset_axis != axis)
        .flat_map(move |offset_axis| {
            let other_axis = 3 - axis - offset_axis;
            [low, high]
                .into_iter()
                .zip([-padding, padding])
                .flat_map(move |(side, offset)| {
                    [low, high].map(|depth| {
                        let mut start = low;
                        start[offset_axis] = side[offset_axis];
                        start[other_axis] = depth[other_axis];
                        let mut end = start;
                        end[axis] = high[axis];
                        let mut delta = DVec3::ZERO;
                        delta[offset_axis] = offset;
                        [start, end, start + delta, end + delta]
                    })
                })
        })
}

pub(super) fn paint(
    painter: &egui::Painter,
    rect: Rect,
    view: &CameraView,
    (low, high): (DVec3, DVec3),
    units: UnitSettings,
    color: Color32,
) {
    let viewport = rect.shrink(8.);
    if !viewport.is_positive() {
        return;
    }
    let center = (low + high) * 0.5;
    let to_screen = |point| rect.min + pv(point);
    let screen_center = view.project(center).map_or(rect.center(), to_screen);
    let matrix = view.matrix();
    let clip_w = (matrix * center.extend(1.)).w.abs();
    let scale = matrix.row(1).truncate().length() * f64::from(rect.height()) * 0.5;
    let padding = OFFSET_POINTS * clip_w / scale;
    let mut labels: Vec<(Rect, egui::Shape)> = Vec::with_capacity(3);
    for axis in 0..3 {
        let extent = high[axis] - low[axis];
        if extent <= 1e-7 {
            continue;
        }
        let text = units.format_length(extent);
        let (label_at_origin, mut label) =
            measurement_tools::measurement_label_shape(painter, Pos2::ZERO, text, color);
        let label_centers = viewport.shrink2(label_at_origin.size() * 0.5);
        if !label_centers.is_positive() {
            continue;
        }
        let mut best: Option<(f64, [DVec3; 4], Pos2)> = None;
        for gap in [padding, padding * 0.55] {
            for points @ [_, _, start, end] in spans([low, high], axis, gap) {
                let projected = view
                    .segment(start, end)
                    .or_else(|| Some((view.project(start)?, view.project(end)?)));
                let Some((start, end)) = projected else {
                    continue;
                };
                let position = to_screen((start + end) * 0.5);
                let at = position.clamp(label_centers.min, label_centers.max);
                let bounds = label_at_origin.translate(at.to_vec2());
                let normal = (end - start).try_normalize();
                let radial = dv(position - screen_center);
                let separation = normal.map_or(radial.length(), |dir| dir.perp_dot(radial).abs());
                // Prefer a clear label near its dimension line and farther from the selection.
                let overlap = labels
                    .iter()
                    .any(|(label, _)| label.expand(4.).intersects(bounds));
                let score = separation.min(400.)
                    - f64::from(at.distance(position)) * 4.
                    - if overlap { 1000. } else { 0. };
                if best.as_ref().is_none_or(|(previous, ..)| score > *previous) {
                    best = Some((score, points, at));
                }
            }
        }
        let at = if let Some((_, [a, b, c, d], at)) = best {
            // Use egui's GPU overlay so model depth cannot hide the dimension lines.
            let stroke = Stroke::new(1., color);
            for (start, end) in [(a, c), (b, d), (c, d)] {
                if let Some((start, end)) = view.segment(start, end) {
                    painter.line_segment([to_screen(start), to_screen(end)], stroke);
                }
            }
            if let (Some(c), Some(d)) = (view.project(c), view.project(d))
                && let Some(direction) = (d - c).try_normalize()
            {
                let tick = pv(DVec2::new(-direction.y, direction.x) * 4. + direction * 3.);
                for point in [to_screen(c), to_screen(d)] {
                    painter.line_segment([point - tick, point + tick], Stroke::new(1.5, color));
                }
            }
            at
        } else {
            // Keep the value readable even when the selected axis is behind the view.
            label_centers.left_top() + egui::vec2(0., (label_at_origin.height() + 4.) * axis as f32)
        };
        let at = at.clamp(label_centers.min, label_centers.max);
        // When offscreen spans clamp to the same viewport edge, use the nearest
        // available row so their labels stay readable.
        let clear = |at: Pos2| {
            label_centers.contains(at)
                && labels.iter().all(|(label, _)| {
                    !label
                        .expand(4.)
                        .intersects(label_at_origin.translate(at.to_vec2()))
                })
        };
        let row_height = label_at_origin.height() + 5.;
        let at = [0., 1., -1., 2., -2.]
            .into_iter()
            .map(|row| at + egui::vec2(0., row * row_height))
            .find(|&at| clear(at))
            .unwrap_or(at);
        label.translate(at.to_vec2());
        labels.push((label_at_origin.translate(at.to_vec2()), label));
    }
    painter.extend(labels.into_iter().map(|(_, label)| label));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dimension_and_extension_lines_follow_world_axes() {
        let low = DVec3::new(-1., 2., 3.);
        let high = DVec3::new(6., 8., 9.);
        for axis in 0..3 {
            for [a, b, c, d] in spans([low, high], axis, 4.) {
                let mut expected = DVec3::ZERO;
                expected[axis] = high[axis] - low[axis];
                assert_eq!(d - c, expected);
                let extension = c - a;
                assert_eq!(extension, d - b);
                assert_eq!(extension[axis], 0.);
                assert_eq!(extension.abs().element_sum(), 4.);
                assert_eq!(extension.length(), 4.);
            }
        }
    }
}
