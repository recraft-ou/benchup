//! Settings previews use the same palette as the workspace without changing the UI context.
use super::*;

pub(super) fn show(ui: &mut egui::Ui, dark: bool, theme: &mut ColorTheme) {
    workshop_controls::tile_grid(
        ui,
        &ColorTheme::ALL,
        ColorTheme::label,
        |ui, choice, label, size| {
            let selected = choice == *theme;
            let appearance = Appearance {
                theme: choice,
                dark,
            };
            let response =
                workshop_controls::thumbnail(ui, label, selected, size, 50., |ui, rect| {
                    paint_workspace(ui, rect, appearance, selected);
                });
            if response.clicked() {
                *theme = choice;
            }
        },
    );
}

fn paint_workspace(ui: &egui::Ui, rect: Rect, appearance: Appearance, selected: bool) {
    if !ui.is_rect_visible(rect) || rect.width() < 30. {
        return;
    }
    let p = ui.painter_at(rect);
    let colors = Palette::new(appearance);
    let surfaces = Surfaces::new(appearance);
    let background = crate::color_theme::viewport_background(appearance)
        .map(|[r, g, b]| Color32::from_rgb(r, g, b))
        .unwrap_or_else(|| {
            if appearance.dark {
                Color32::from_gray(32)
            } else {
                colors.canvas
            }
        });
    let panel = Palette::for_ui(ui);
    let corner = rect.min;
    let bar = |x, y, w, h, fill| {
        let start = corner + egui::vec2(x, y);
        p.rect_filled(Rect::from_min_size(start, egui::vec2(w, h)), 1, fill);
    };
    let split = (rect.width() * 0.69).round();
    let side = rect.width() - split;
    p.rect_filled(rect, 4, background);
    bar(0., 0., rect.width(), 10., surfaces.header);
    bar(4., 3., 14., 4., colors.accent);
    bar(21., 3., 4., 4., colors.ink);
    bar(28., 3., 4., 4., colors.muted);
    bar(
        split,
        10.,
        side,
        rect.height() - 10.,
        if appearance.dark {
            colors.paper
        } else {
            colors.surface
        },
    );
    bar(split + 4., 15., side - 8., 3., colors.ink);
    bar(split + 4., 23., side - 8., 3., colors.accent);
    bar(split + 4., 31., (side - 8.) * 0.65, 3., colors.muted);
    let center = corner + egui::vec2(split * 0.5, 30.);
    let cube = |points: [(f32, f32); 4], tint| {
        p.add(egui::Shape::convex_polygon(
            points
                .into_iter()
                .map(|(x, y)| center + egui::vec2(x, y))
                .collect(),
            background.lerp_to_gamma(colors.accent, tint),
            Stroke::NONE,
        ));
    };
    cube([(-12., -7.), (0., -13.), (12., -7.), (0., -1.)], 0.55);
    cube([(-12., -6.), (-1., 0.), (-1., 13.), (-12., 7.)], 0.8);
    cube([(1., 0.), (12., -6.), (12., 7.), (1., 13.)], 1.);
    p.rect_stroke(
        rect,
        4,
        Stroke::new(1., colors.border),
        egui::StrokeKind::Inside,
    );
    if selected {
        let at = rect.right_top() + egui::vec2(-11., 11.);
        p.circle_filled(at, 8., panel.green);
        p.add(egui::Shape::line(
            vec![
                at + egui::vec2(-4., 0.),
                at + egui::vec2(-1., 3.),
                at + egui::vec2(4., -3.),
            ],
            Stroke::new(1.8, panel.surface),
        ));
    }
}
