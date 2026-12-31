//! Dimensioned inspection diagrams for the current finding. The detail
//! inset and the large section use the same measurements and fix choice.
use super::*;
pub(super) fn paint(ui: &egui::Ui, rect: Rect, f: &Finding, fix: Option<&Fix>, c: &State) {
    let palette = Palette::for_ui(ui);
    let p = ui.painter().with_clip_rect(rect);
    let scale = (rect.width() / 296.).min(rect.height() / 180.).min(3.);
    let at = |x: f32, y: f32| rect.center() + egui::vec2(x - 148., y - 90.) * scale;
    let ink = palette.ink;
    let blue = Color32::from_rgb(143, 184, 194);
    let honey = Color32::from_rgb(226, 178, 117);
    let timber = Color32::from_rgb(238, 207, 158);
    let border = Color32::from_rgb(86, 67, 48);
    let accent = if fix.is_some() {
        palette.green
    } else {
        palette.accent
    };
    let text = |x, y, label: &str, color| {
        p.text(
            at(x, y),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional((scale * 11.8).clamp(10., 23.)),
            color,
        );
    };
    let path = |points: &[(f32, f32)], color| {
        p.add(egui::Shape::line(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            Stroke::new(scale.max(1.), color),
        ));
    };
    let block = |x: f32, y: f32, w: f32, h: f32, color: Color32| {
        p.rect(
            Rect::from_min_max(at(x, y), at(x + w, y + h)),
            0,
            color,
            Stroke::new(scale.max(1.), border),
            egui::StrokeKind::Inside,
        );
    };
    let poly = |points: &[(f32, f32)], color| {
        p.add(egui::Shape::convex_polygon(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            color,
            Stroke::new(scale.max(1.), border),
        ));
    };
    let dim = |x: f32, y: f32, end: f32, label: &str, color| {
        path(&[(x, y), (end, y)], color);
        for u in [x, end] {
            path(&[(u, y - 4.), (u, y + 4.)], color);
        }
        text((x + end) * 0.5, y - 10., label, color);
    };
    match f.kind {
        Collision => {
            let width = c.report.boards[&f.parts[2]].dimensions[0];
            let depth = (134. * (f.size / width.max(0.001)) as f32).clamp(28., 123.);
            let cross = (depth * (f.measure / f.size.max(0.001)) as f32).clamp(4., depth - 1.);
            let d = if let Some(Fix::Shorten(v)) = fix {
                depth * (v[0] / f.size) as f32
            } else {
                depth
            };
            let tip = if matches!(fix, Some(Fix::Mitre(_))) {
                cross
            } else {
                0.
            };
            let (x, y) = (100., 13.);
            block(x, y, 134., 134., timber);
            for i in 1..44 {
                let u = i as f32 * 268. / 44.;
                path(
                    &[
                        (x + u.min(134.), y + (u - 134.).max(0.)),
                        (x + (u - 134.).max(0.), y + u.min(134.)),
                    ],
                    Color32::from_black_alpha(42),
                );
            }
            let (left, top) = (x + depth - cross, y + depth - cross);
            let (right, bottom) = (x + depth, y + depth);
            block(left - 5., y - 10., cross + 10., 10., honey);
            poly(
                &[
                    (left, y),
                    (right, y),
                    (right, y + d),
                    (left + tip, y + d),
                    (left, y + d - tip),
                ],
                honey,
            );
            block(x - 67., top - 9., 67., cross + 18., blue);
            poly(
                &[
                    (x, top),
                    (x + d - tip, top),
                    (x + d, top + tip),
                    (x + d, bottom),
                    (x, bottom),
                ],
                blue,
            );
            if fix.is_none() {
                block(left, top, cross, cross, palette.accent);
                path(&[(left, top), (right, bottom)], Color32::WHITE);
                path(&[(left, bottom), (right, top)], Color32::WHITE);
            }
            let note = if tip > 0. {
                "45°".to_string()
            } else if fix.is_none() {
                mm(f.measure)
            } else {
                mm(0.)
            };
            path(
                &[
                    (right - cross / 2., bottom - cross / 2.),
                    (220., 54.),
                    (272., 54.),
                ],
                accent,
            );
            text(251., 43., &note, accent);
            dim(
                x,
                top - 6.,
                x + d,
                &mm(if let Some(Fix::Shorten(v)) = fix {
                    v[0]
                } else {
                    f.size
                }),
                border,
            );
            dim(x, 166., x + 134., &mm(width), ink);
        }
        Roundover => {
            let radius = match fix {
                Some(Fix::Radius(v)) => *v,
                Some(Fix::RemoveProfile) => 0.,
                _ => f.measure,
            };
            let h = 76.;
            let r = (h * (radius / f.size.max(0.0001)) as f32).min(125.);
            block(47., 34., 194., h, timber);
            let arc: Vec<_> = (0..=36)
                .map(|i| {
                    let a = i as f32 * std::f32::consts::FRAC_PI_2 / 36.;
                    (47. + r - r * a.cos(), 34. + r - r * a.sin())
                })
                .collect();
            path(&arc, accent);
            text(173., 74., &format!("R {}", mm(radius)), border);
            text(150., 145., &mm(f.size), ink);
            path(
                &[(247., 34.), (253., 34.), (253., 34. + h), (247., 34. + h)],
                ink,
            );
        }
        Overlap => {
            block(48., 12., 70., 135., timber);
            block(118., 57., 135., 48., blue);
            if !matches!(fix, Some(Fix::Trim { .. })) {
                if fix.is_none() {
                    block(89., 57., 29., 48., palette.accent);
                } else {
                    block(89., 69., 29., 24., blue);
                }
                dim(89., 46., 118., &mm(f.measure), ink);
            }
            if f.size > 0. {
                dim(
                    118.,
                    159.,
                    253.,
                    &mm(if matches!(fix, Some(Fix::Trim { .. })) {
                        f.size - f.measure
                    } else {
                        f.size
                    }),
                    ink,
                );
            }
        }
        Thin | Missing => {
            let thickness = if let Some(Fix::Stock(id)) = fix {
                c.catalog[id].dimensions[0] as f64 / 10000.
            } else {
                f.measure
            };
            let ratio = (thickness / f.size.max(0.0001)) as f32;
            block(27., 40., 104., 80., blue);
            let h = (ratio * 80.).min(115.);
            if h > 0. {
                block(164., 120. - h, 104., h, honey);
            }
            path(&[(20., 40.), (277., 40.)], accent);
            text(78., 138., &mm(f.size), ink);
            text(215., 138., &mm(thickness), accent);
        }
        Grain => {
            block(30., 42., 236., 95., honey);
            for x in [63., 233.] {
                path(&[(x, 23.), (x, 153.)], border);
                for (y, delta) in [(23., 6.), (153., -6.)] {
                    path(&[(x - 5., y + delta), (x, y), (x + 5., y + delta)], border);
                }
            }
            dim(78., 96., 218., &mm(f.measure), border);
        }
        Assembly | Cut => {
            block(30., 35., 36., 100., honey);
            block(230., 35., 36., 100., honey);
            block(97., 78., 102., 14., blue);
            for (x, d) in [(70., 1.), (226., -1.)] {
                path(&[(x, 85.), (x + d * 20., 85.)], ink);
                path(
                    &[(x + d * 14., 79.), (x + d * 20., 85.), (x + d * 14., 91.)],
                    ink,
                );
            }
        }
    }
}
