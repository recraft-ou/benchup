//! An angular dimension is attached to two projected edges. The fractions
//! clicked disambiguate which of the four sectors to measure at a crossing.
use super::*;
use benchup_core::document::{DrawingAnchor, DrawingAnnotation};
use page::PlacedView;

#[derive(Clone, Copy)]
struct Pick {
    view: u32,
    edge: DrawingEdge,
    t: f32,
}

#[derive(Default)]
pub(super) struct Picker {
    first: Option<Pick>,
    pending: Option<DrawingAnnotation>,
    invalid: bool,
}

fn cross(a: Vec2, b: Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}

// Only the arc follows the projection. Preserve the selected sector by
// orienting the original 3D vectors toward the same ends as the paper rays.
pub(super) fn degrees(a: DVec3, b: DVec3) -> f64 {
    a.cross(b).length().atan2(a.dot(b)).to_degrees()
}

struct Angle {
    towards: [bool; 2],
    origin: Pos2,
    rays: [Vec2; 2],
    sweep: f32,
    extent: f32,
    gaps: [f32; 2],
}

impl Angle {
    fn new(lines: [[Pos2; 2]; 2], towards: [bool; 2]) -> Option<Self> {
        let axes = lines.map(|[a, b]| (b - a).normalized());
        let det = cross(axes[0], axes[1]);
        if det.abs() < 1e-5 {
            return None;
        }
        let origin = lines[0][0] + axes[0] * (cross(lines[1][0] - lines[0][0], axes[1]) / det);
        let rays = std::array::from_fn(|i| if towards[i] { axes[i] } else { -axes[i] });
        let sweep = cross(rays[0], rays[1]).atan2(rays[0].dot(rays[1]));
        let extent = (0..2)
            .map(|i| (lines[i][usize::from(towards[i])] - origin).dot(rays[i]))
            .fold(f32::INFINITY, f32::min);
        let gaps = std::array::from_fn(|i| {
            (lines[i][usize::from(!towards[i])] - origin)
                .dot(rays[i])
                .max(0.)
        });
        (extent > 0.0001).then_some(Self {
            towards,
            origin,
            rays,
            sweep,
            extent,
            gaps,
        })
    }

    fn from_clicks(lines: [[Pos2; 2]; 2], t: [f32; 2]) -> Option<([bool; 2], Self)> {
        let axes = lines.map(|[a, b]| b - a);
        let det = cross(axes[0], axes[1]);
        if det.abs() <= 1e-5 * axes[0].length() * axes[1].length() {
            return None;
        }
        let delta = lines[1][0] - lines[0][0];
        let towards = std::array::from_fn(|i| {
            let at = cross(delta, axes[1 - i]) / det;
            // At a shared endpoint choose the ray into the segment, even
            // when the pointer landed just outside its end.
            if (at - t[i]).abs() < 0.0001 {
                at < 0.5
            } else {
                t[i] > at
            }
        });
        Some((towards, Self::new(lines, towards)?))
    }

    fn label(&self, frame: Rect) -> Pos2 {
        let bisector = (self.rays[0] + self.rays[1]).normalized();
        let distance = (self.extent * 0.52).clamp(34., 68.);
        frame
            .shrink2((frame.size() * 0.45).min(egui::vec2(26., 10.)))
            .clamp(self.origin + bisector * distance)
    }

    fn draw(
        &self,
        vectors: [DVec3; 2],
        ink: &mut layout::Ink,
        label: Pos2,
        frame: Rect,
        units: benchup_core::UnitSettings,
        tolerance: Option<benchup_core::document::DrawingTolerance>,
    ) -> Rect {
        let [a, b] = std::array::from_fn(|i| {
            if self.towards[i] {
                vectors[i]
            } else {
                -vectors[i]
            }
        });
        let text = tolerance::angle(units, degrees(a, b), tolerance);
        let font = 11.;
        let size = egui::vec2(
            crate::pdf_header::paper_width(&text, font) as f32,
            font as f32,
        );
        let label = frame
            .shrink2((size * 0.5).min(frame.size() * 0.49))
            .clamp(label);
        let radial = label - self.origin;
        let radius = (radial.length() - radial.normalized().abs().dot(size) * 0.5 - 3.).max(7.);
        let segments = ((self.sweep.abs() * radius / 3.).ceil() as usize).clamp(8, 96);
        let point = |i| {
            self.origin
                + egui::emath::Rot2::from_angle(self.sweep * (i as f32 / segments as f32))
                    * self.rays[0]
                    * radius
        };
        for i in 0..segments {
            ink.line(point(i), point(i + 1), 1.);
        }
        for (i, ray) in self.rays.iter().enumerate() {
            let end = self.origin + *ray * radius;
            ink.line(
                self.origin,
                self.origin + *ray * (radius + 3.).max(self.gaps[i]),
                0.65,
            );
            let tangent =
                egui::vec2(-ray.y, ray.x) * self.sweep.signum() * if i == 0 { 1. } else { -1. };
            for side in [-1., 1.] {
                ink.line(end, end + tangent * 3. + *ray * side * 1.2, 0.9);
            }
        }
        ink.label(label, text, font as f32, true);
        Rect::from_center_size(label, size)
    }
}

pub(super) fn can_measure(view: &PlacedView, frame: Rect, edges: &[projection::Edge]) -> bool {
    let Some(first) = edges.first() else {
        return false;
    };
    let dir = |e: &projection::Edge| (e.ends[1] - e.ends[0]).normalized();
    let axis = dir(first);
    if edges.iter().all(|e| cross(axis, dir(e)).abs() <= 1e-5) {
        return false;
    }
    edges.iter().enumerate().any(|(i, &a)| {
        edges[i + 1..].iter().any(|&b| {
            Angle::from_clicks([view.ends(a), view.ends(b)], [0.5; 2])
                .is_some_and(|(_, angle)| frame.contains(angle.origin))
        })
    })
}

pub(super) fn render(
    view: &PlacedView,
    frame: Rect,
    note: &DrawingAnnotation,
    units: benchup_core::UnitSettings,
    effective: Option<DrawingTolerance>,
    ink: &mut layout::Ink,
) -> Option<Rect> {
    let [
        DrawingAnchor::AngleEdge(a, da),
        DrawingAnchor::AngleEdge(b, db),
    ] = note.anchors.as_slice()
    else {
        return None;
    };
    let edges = [
        *view.projection.edges.get(a)?,
        *view.projection.edges.get(b)?,
    ];
    let lines = edges.map(|edge| view.ends(edge));
    let angle = Angle::new(lines, [*da, *db])?;
    let label = frame.min + Vec2::from(note.label) * frame.size();
    if !frame.contains(angle.origin) || !label.is_finite() {
        return None;
    }
    Some(angle.draw(edges.map(|e| e.vector), ink, label, frame, units, effective))
}

impl Picker {
    pub fn placing(&self) -> bool {
        self.pending.is_some()
    }

    pub fn hint(&self) -> &'static str {
        if self.invalid {
            tr!("drawings.angle_invalid")
        } else if self.first.is_some() {
            tr!("drawings.angle_second")
        } else {
            tr!("drawings.angle_first")
        }
    }

    pub fn interact(
        &mut self,
        ui: &egui::Ui,
        page: &page::Page,
        image: Rect,
        response: &egui::Response,
        units: benchup_core::UnitSettings,
        effective: Option<DrawingTolerance>,
    ) -> Option<DrawingAnnotation> {
        let zoom = image.width() / page.size.x;
        let screen = |p: Pos2| image.min + p.to_vec2() * zoom;
        let pointer = response
            .hover_pos()
            .map(|p| ((p - image.min) / zoom).to_pos2());
        let hovered = pointer.and_then(|p| page.layers.iter().rposition(|l| l.rect.contains(p)));
        self.invalid = false;
        if let Some(note) = &mut self.pending {
            // The two rays are locked. Only the label and arc radius follow the pointer.
            let Some(i) = page.blocks.iter().position(|b| b.id == note.view) else {
                self.pending = None;
                return None;
            };
            let layer = &page.layers[i];
            let frame = layer.rect;
            note.label = ((pointer? - frame.min) / frame.size())
                .clamp(egui::vec2(0.04, 0.06), egui::vec2(0.96, 0.94))
                .into();
            let mut ink = layout::Ink::default();
            ink.color(ANNOTATION_INK);
            if layer
                .view
                .as_ref()
                .and_then(|v| render(v, frame, note, units, effective, &mut ink))
                .is_none()
            {
                self.pending = None;
                return None;
            }
            let clip = Rect::from_min_max(screen(frame.min), screen(frame.max));
            ink.paint_at(
                &ui.painter().with_clip_rect(clip.intersect(ui.clip_rect())),
                image.min,
                zoom,
            );
            return if response.clicked() {
                self.pending.take()
            } else {
                None
            };
        }
        if let Some(first) = self.first {
            let layer = page
                .blocks
                .iter()
                .position(|b| b.id == first.view)
                .map(|i| &page.layers[i]);
            if let Some(layer) = layer
                && let Some(view) = &layer.view
                && let Some(edge) = view.projection.edges.get(&first.edge)
            {
                let clip = Rect::from_min_max(screen(layer.rect.min), screen(layer.rect.max));
                let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
                view.highlight(
                    &painter,
                    image.min,
                    zoom,
                    *edge,
                    Stroke::new(3., ANNOTATION_INK),
                );
            } else {
                self.first = None;
            }
        }
        let Some(i) = hovered else {
            if response.clicked() {
                self.first = None;
            }
            return None;
        };
        let layer = &page.layers[i];
        let view = layer.view.as_ref()?;
        let p = pointer?;
        let edge = view.nearest(p, 6. / zoom)?;
        let line = view.ends(edge);
        let clip = Rect::from_min_max(screen(layer.rect.min), screen(layer.rect.max));
        let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
        view.highlight(
            &painter,
            image.min,
            zoom,
            edge,
            Stroke::new(2.5, ANNOTATION_INK),
        );
        let d = line[1] - line[0];
        let hit = Pick {
            view: page.blocks[i].id,
            edge: edge.id,
            t: ((p - line[0]).dot(d) / d.length_sq()).clamp(0., 1.),
        };
        let Some(first) = self.first.filter(|f| f.view == hit.view) else {
            if response.clicked() {
                self.first = Some(hit);
            }
            return None;
        };
        let first_edge = *view.projection.edges.get(&first.edge)?;
        let lines = [view.ends(first_edge), line];
        let Some((towards, angle)) = Angle::from_clicks(lines, [first.t, hit.t])
            .filter(|(_, angle)| layer.rect.contains(angle.origin))
        else {
            self.invalid = edge.id != first.edge || response.clicked();
            return None;
        };
        let label = angle.label(layer.rect);
        let mut ink = layout::Ink::default();
        ink.color(ANNOTATION_INK);
        angle.draw(
            [first_edge.vector, edge.vector],
            &mut ink,
            label,
            layer.rect,
            units,
            effective,
        );
        ink.paint_at(&painter, image.min, zoom);
        if !response.clicked() {
            return None;
        }
        self.first = None;
        self.pending = Some(DrawingAnnotation {
            view: hit.view,
            tolerance: None,
            kind: DrawingTool::Angle,
            anchors: vec![
                DrawingAnchor::AngleEdge(first.edge, towards[0]),
                DrawingAnchor::AngleEdge(hit.edge, towards[1]),
            ],
            label: ((label - layer.rect.min) / layer.rect.size()).into(),
            text: String::new(),
            running: false,
        });
        ui.ctx().request_repaint();
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_angle_isometric_corner_labels_model_angle_in_preview_and_pdf() {
        let p = egui::pos2;
        let lines = [
            [p(10., 100.), p(96.60254, 50.)],
            [p(96.60254, 150.), p(10., 100.)],
        ];
        let (_, angle) = Angle::from_clicks(lines, [0.5, 0.5]).unwrap();
        assert!((angle.sweep.abs().to_degrees() - 60.).abs() < 0.001);
        let units = benchup_core::UnitSettings::default();
        for (second, expected) in [(-DVec3::Y, 90.), (DVec3::X - DVec3::Y, 135.)] {
            let mut ink = layout::Ink::default();
            angle.draw(
                [DVec3::X, second],
                &mut ink,
                p(75., 100.),
                Rect::from_min_max(Pos2::ZERO, p(200., 200.)),
                units,
                None,
            );
            let label = units.format_angle(expected);
            assert!(ink.texts().any(|t| t == label));
            let mut pdf = String::new();
            ink.write_pdf(&mut pdf, 0., 200., 1.);
            assert!(pdf.contains(&label.replace('°', r"\260")));
        }
    }

    #[test]
    fn drawings_angle_uses_clicked_sector_and_extends_short_edges() {
        let p = egui::pos2;
        let crossing = [[p(0., 50.), p(100., 50.)], [p(0., 0.), p(100., 100.)]];
        for (hits, expected) in [([0.8, 0.8], 45.), ([0.2, 0.8], 135.), ([0.8, 0.2], 135.)] {
            let (towards, angle) = Angle::from_clicks(crossing, hits).unwrap();
            assert!(angle.origin.distance(p(50., 50.)) < 0.001);
            assert!((angle.sweep.to_degrees().abs() - expected).abs() < 0.001);
            let scaled = crossing.map(|line| line.map(|q| q * 0.5 + egui::vec2(15., 25.)));
            let restored = Angle::new(scaled, towards).unwrap();
            assert!((angle.sweep - restored.sweep).abs() < 0.0001);
        }
        let gap = [[p(5., 10.), p(25., 10.)], [p(70., 25.), p(70., 60.)]];
        let (_, angle) = Angle::from_clicks(gap, [0.5, 0.5]).unwrap();
        assert_eq!(angle.gaps, [45., 15.]);
        assert_eq!(angle.sweep.to_degrees().abs(), 90.);
        for other in [gap[0], [p(0., 30.), p(100., 30.)], [p(30., 30.); 2]] {
            assert!(Angle::from_clicks([gap[0], other], [0.3, 0.7]).is_none());
        }
    }
}
