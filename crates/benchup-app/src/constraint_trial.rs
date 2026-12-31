//! An isolated two-board sketch. Its fixed-size egui primitives are rendered
//! by the UI GPU pass. It never transforms the document or its scene buffers.
use super::*;

#[derive(Default)]
pub(super) struct Trial {
    progress: f32,
    start: Option<f64>,
}

pub(super) fn cube(p: &egui::Painter, center: Pos2, color: Color32) {
    let point = |x, y| center + egui::vec2(x, y);
    let s = Stroke::new(1.4, color);
    p.add(egui::Shape::closed_line(
        vec![
            point(0., -10.),
            point(8., -5.),
            point(8., 5.),
            point(0., 10.),
            point(-8., 5.),
            point(-8., -5.),
        ],
        s,
    ));
    p.line(vec![point(-8., -5.), center, point(8., -5.)], s);
    p.line_segment([center, point(0., 10.)], s);
}

pub(super) fn symbol(p: &egui::Painter, c: Pos2, k: RelationKind, card: Card) {
    let [a, b] = [card.accent, card.reference];
    let line = |x, y, u, v, col| {
        p.line_segment(
            [c + egui::vec2(x, y), c + egui::vec2(u, v)],
            Stroke::new(2., col),
        );
    };
    match k {
        Parallel => {
            line(-14., 0., 9., -8., b);
            line(-9., 8., 14., 0., a);
        }
        Perpendicular => {
            line(-8., -9., -8., 8., b);
            line(-8., 3., -3., 3., b);
            line(-3., 3., -3., 8., b);
            line(-15., 8., 15., 8., a);
        }
        Distance => {
            line(-15., -8., 15., -8., b);
            line(-15., 8., 15., 8., a);
            line(0., -5., 0., 5., b);
            for s in [-1., 1.] {
                for v in [-1., 1.] {
                    line(0., 5. * s, v * 2.5, 2. * s, b);
                }
            }
        }
        Rigid => {
            line(-14., -9., 14., -4., b);
            line(-14., 5., 14., 8., a);
            line(-8., -8., -10., 5., b);
            line(10., -5., 8., 7., b);
        }
        Coincident => {
            line(-14., -1., 14., -1., b);
            p.circle_stroke(c, 3., Stroke::new(2., b));
            line(-10., 1., 10., 1., a);
        }
    }
}

#[derive(Clone, Copy)]
struct Pose {
    a: Pos2,
    b: Pos2,
    angle: f32,
    rotation: f32,
}
impl Pose {
    fn at(kind: RelationKind, t: f32) -> Self {
        let shift = (2. * t).min(1.);
        let angle = -0.34 * (2. * t - 1.).max(0.);
        let mut b = egui::pos2(212. + 51. * shift, 123. - 15. * shift);
        let mut rotation = angle;
        let a = match kind {
            Parallel => egui::pos2(197., 242.),
            Perpendicular => {
                rotation -= std::f32::consts::FRAC_PI_2;
                egui::pos2(172., 233.)
            }
            Coincident => {
                b.y += 75.;
                b
            }
            Distance => b + (-Vec2::angled(angle).rot90()) * 120.,
            Rigid => {
                rotation += 0.25;
                b - Vec2::angled(angle) * 46. + (-Vec2::angled(angle).rot90()) * 124.
            }
        };
        Self {
            a,
            b,
            angle,
            rotation,
        }
    }
}

impl Trial {
    pub(super) fn show(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        left: bool,
        kind: RelationKind,
        value: Option<&str>,
    ) {
        let ctx = ui.ctx();
        let now = ctx.input(|i| i.time);
        if let Some(start) = self.start {
            self.progress = (((now - start) / 2.85) as f32).clamp(0., 1.);
            if self.progress >= 1. {
                self.start = None;
            } else {
                ctx.request_repaint();
            }
        }
        let colors = Card::new(ui, 342.);
        let mut side = rect.shrink2(egui::vec2(18., 0.));
        let reserved = if rect.width() < 776. { 322. } else { 360. };
        if left {
            side.min.x += reserved;
        } else {
            side.max.x -= reserved;
        }
        let p = ui.painter().with_clip_rect(rect);
        p.rect_filled(rect, 0, Palette::for_ui(ui).canvas);
        ui.interact(
            rect,
            ui.scope_id().with("trial_surface"),
            Sense::click_and_drag(),
        );
        let mut bounds = side;
        bounds.min.y += 90.;
        bounds.max.y -= 205.;
        if bounds.width() < 120. || bounds.height() < 100. {
            return;
        }
        let center = bounds.center();
        let scale = (bounds.width() / 500.)
            .min(bounds.height() / 405.)
            .min(1.48);
        let project = |pos: Pos2| center + (pos - egui::pos2(250., 180.)) * scale;
        let draw = |pose: Pose, ghost: bool| {
            let board = |o: Pos2, angle: f32, len: f32, sign: f32, col: Color32| {
                let along = Vec2::angled(angle) * (len * 0.5);
                let normal = (-Vec2::angled(angle).rot90()) * sign * 35.;
                let points =
                    [o - along, o + along, o + along + normal, o - along + normal].map(project);
                if ghost {
                    for i in 0..4 {
                        p.add(egui::Shape::dashed_line(
                            &[points[i], points[(i + 1) % 4]],
                            Stroke::new(1., colors.controls.muted.gamma_multiply(0.58)),
                            5.,
                            5.,
                        ));
                    }
                    return;
                }
                let wood = colors.controls.surface.lerp_to_gamma(col, 0.18);
                p.add(egui::Shape::convex_polygon(
                    points.to_vec(),
                    wood,
                    Stroke::new(1., colors.controls.border),
                ));
                for i in 1..7 {
                    let t = i as f32 / 7.;
                    p.line_segment(
                        [points[0].lerp(points[3], t), points[1].lerp(points[2], t)],
                        Stroke::new(1., col.gamma_multiply(0.12)),
                    );
                }
                p.line_segment([points[0], points[1]], Stroke::new(3.7, col));
            };
            board(
                pose.b,
                pose.angle,
                if kind == Coincident { 275. } else { 227. },
                -1.,
                colors.reference,
            );
            board(
                pose.a,
                pose.rotation,
                if kind == Perpendicular { 140. } else { 158. },
                1.,
                colors.accent,
            );
        };
        let time = (1. - (self.progress * std::f32::consts::PI).cos()) * 0.5;
        if time > 0.02 {
            draw(Pose::at(kind, 0.), true);
        }
        let pose = Pose::at(kind, time);
        draw(pose, false);
        let (a, b) = (project(pose.a), project(pose.b));
        let x = Vec2::angled(pose.angle);
        let y = -x.rot90();
        let line = |points: &[Pos2]| {
            p.add(egui::Shape::dashed_line(
                points,
                Stroke::new(1.5, colors.controls.muted),
                5.,
                5.,
            ));
        };
        let label = |pos: Pos2, text: &str, color| {
            let galley = p.layout_no_wrap(text.into(), semibold(12.), color);
            let r = Rect::from_center_size(pos, galley.size() + egui::vec2(16., 10.));
            p.rect(
                r,
                8,
                colors.paper,
                Stroke::new(1., colors.paper.lerp_to_gamma(color, 0.5)),
                egui::StrokeKind::Inside,
            );
            p.galley(r.center() - galley.size() * 0.5, galley, color);
        };
        match kind {
            Perpendicular => {
                let joint = a + y * (b - a).dot(y);
                line(&[a, joint, b]);
                p.line(
                    vec![joint + y * 15., joint + (x + y) * 15., joint + x * 15.],
                    Stroke::new(2., colors.accent),
                );
            }
            Distance => {
                line(&[a, b]);
                for (o, d) in [(a, -y), (b, y)] {
                    for s in [-1., 1.] {
                        p.line_segment(
                            [o + d * 7., o + d * 14. + x * s * 5.],
                            Stroke::new(2., colors.accent),
                        );
                    }
                }
                if let Some(text) = value {
                    label(a.lerp(b, 0.5), text, colors.controls.ink);
                }
            }
            Rigid => {
                for i in [-1., 0., 1.] {
                    line(&[
                        a + Vec2::angled(pose.rotation) * i * 40. * scale,
                        b + x * i * 40. * scale,
                    ]);
                }
            }
            Coincident => {
                p.line_segment(
                    [b - x * 74. * scale - y * 2., b + x * 74. * scale - y * 2.],
                    Stroke::new(3., colors.reference),
                );
            }
            Parallel => {}
        }
        p.circle(
            b,
            if kind == Coincident { 9. } else { 6. },
            colors.paper,
            Stroke::new(2., colors.reference),
        );
        p.circle_filled(a, 5., colors.accent);
        label(
            a - Vec2::angled(pose.rotation).rot90()
                * (if kind == Perpendicular {
                    (82. * scale).max(95.)
                } else {
                    (65. * scale).max(40.)
                }),
            &format!("A   {}", tr!("rel.constrained")),
            colors.accent,
        );
        label(
            b - y * (65. * scale).max(40.),
            &format!("B   {}", tr!("rel.anchor")),
            colors.reference,
        );
        label(
            egui::pos2(
                rect.left()
                    + 13.
                    + p.layout_no_wrap(tr!("sheet.isolated").into(), semibold(12.), colors.accent)
                        .size()
                        .x
                        / 2.,
                rect.top() + 22.,
            ),
            tr!("sheet.isolated"),
            colors.accent,
        );
        let width = (side.width() - 8.).min(408.);
        let start = egui::pos2(center.x - width / 2., side.bottom() - 194.);
        egui::Area::new(egui::Id::unique("relationship_trial"))
            .order(egui::Order::Foreground)
            .fixed_pos(start)
            .movable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .corner_radius(12)
                    .inner_margin(12)
                    .fill(colors.paper)
                    .show(ui, |ui| {
                        ui.set_width(width - 26.);
                        ui.spacing_mut().interact_size.y = 22.;
                        ui.spacing_mut().item_spacing.y = 8.;
                        ui.horizontal_wrapped(|ui| {
                            let labels = [tr!("rel.constrained_edge"), tr!("rel.anchor")];
                            let gap = (ui.available_width()
                                - labels
                                    .iter()
                                    .map(|s| {
                                        ui.painter()
                                            .layout_no_wrap(
                                                s.to_string(),
                                                FontId::proportional(12.),
                                                colors.controls.ink,
                                            )
                                            .size()
                                            .x
                                    })
                                    .sum::<f32>()
                                - 72.)
                                / 2.;
                            ui.add_space(gap.max(0.));
                            for (b, title) in [
                                (false, tr!("rel.constrained_edge")),
                                (true, tr!("rel.anchor")),
                            ] {
                                let (r, _) =
                                    ui.allocate_exact_size(Vec2::splat(20.), Sense::hover());
                                colors.mark(ui.painter(), r.center(), b);
                                ui.label(egui::RichText::new(title).size(12.));
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.;
                            let text = if self.start.is_some() {
                                tr!("sheet.pause")
                            } else {
                                tr!("sheet.move")
                            };
                            if ui
                                .add(egui::Button::new(text).min_size(egui::vec2(94., 32.)))
                                .clicked()
                            {
                                if self.start.take().is_none() {
                                    if self.progress >= 1. {
                                        self.progress = 0.;
                                    }
                                    self.start = Some(now - f64::from(self.progress) * 2.85);
                                }
                                ctx.request_repaint();
                            }
                            ui.spacing_mut().slider_width = ui.available_width();
                            if ui
                                .control_slider(
                                    egui::Slider::new(&mut self.progress, 0.0..=1.)
                                        .show_value(false),
                                )
                                .accessible_name(tr!("sheet.move"))
                                .changed()
                            {
                                self.start = None;
                            }
                        });
                    });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn movement_examples_preserve_only_the_requested_geometry() {
        for t in [0., 0.25, 0.5, 0.75, 1.] {
            let pose = Pose::at(Perpendicular, t);
            assert!(
                Vec2::angled(pose.rotation)
                    .dot(Vec2::angled(pose.angle))
                    .abs()
                    < 1e-5
            );
            assert_eq!(pose.a, Pose::at(Perpendicular, 0.).a);
            let pose = Pose::at(Coincident, t);
            assert_eq!(pose.a, pose.b);
            let pose = Pose::at(Distance, t);
            assert!((pose.a.distance(pose.b) - 120.).abs() < 0.001);
            let pose = Pose::at(Rigid, t);
            assert!(((pose.a - pose.b).dot(Vec2::angled(pose.angle)) + 46.).abs() < 0.001);
            assert!((pose.rotation - pose.angle - 0.25).abs() < 0.001);
            let pose = Pose::at(Parallel, t);
            assert_eq!(pose.angle, pose.rotation);
            assert_eq!(pose.a, Pose::at(Parallel, 0.).a);
        }
    }
}
