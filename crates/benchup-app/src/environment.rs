use crate::theme::ControlUi as _;
use benchup_core::tr;
use crate::natural_text::TextUi as _;
use crate::inspector_table::{Column, InspectorTable};
use eframe::egui::{self, Color32, Rect};
use benchup_core::{Camera, DisplaySettings, Projection};
use crate::color_theme::{Appearance, viewport_background, viewport_glow};

/// Adapt the default environment without changing saved or custom project colors.
pub fn for_theme(display: &DisplaySettings, appearance: impl Into<Appearance>) -> DisplaySettings {
    let appearance = appearance.into();
    let dark = appearance.dark;
    const LEGACY_BACKGROUND: [u8; 3] = [240, 242, 234];
    const PREVIOUS_BACKGROUND: [u8; 3] = [244; 3];
    let mut themed = display.clone();
    let defaults = DisplaySettings::default();
    // Older projects and preferences serialized the default color.
    let legacy_default = display.background == LEGACY_BACKGROUND;
    if display.background == defaults.background
        || display.background == PREVIOUS_BACKGROUND
        || (!display.environment_horizon && legacy_default)
    {
        themed.background = if let Some(background) = viewport_background(appearance)
            && (dark || !display.environment_horizon)
        {
            background
        } else if dark {
            [32; 3]
        } else if display.environment_horizon {
            display.background
        } else {
            defaults.background
        };
    } else if dark && legacy_default {
        themed.background = viewport_background(appearance).unwrap_or([28, 34, 30]);
    }
    if dark {
        for (color, light, dark) in [
            (&mut themed.sky_color, defaults.sky_color, [34, 46, 61]),
            (
                &mut themed.ground_color,
                defaults.ground_color,
                [43, 47, 41],
            ),
            (
                &mut themed.horizon_color,
                defaults.horizon_color,
                [62, 72, 76],
            ),
        ] {
            if *color == light {
                *color = dark;
            }
        }
    }
    themed
}

/// A distant backdrop, painted before the depth-tested model. Ground is a
/// color, so orbiting below Z=0 never hides the user's model.
pub fn paint(
    painter: &egui::Painter,
    rect: Rect,
    camera: &Camera,
    display: &DisplaySettings,
    appearance: impl Into<Appearance>,
    sun_visible: bool,
) {
    let appearance = appearance.into();
    if !display.environment_horizon {
        // Fog fades the model into one color, so it needs a flat background.
        if !display.fog
            && viewport_background(appearance) == Some(display.background)
            && let Some([center, edge]) = viewport_glow(appearance)
        {
            painter.add(glow(rect, center, edge));
            return;
        }
        let [r, g, b] = display.background;
        painter.rect_filled(rect, 0., Color32::from_rgb(r, g, b));
        return;
    }
    painter.add(backdrop(rect, camera, display, appearance.dark));
    // Editing emphasis can suppress face shadows without hiding the user's sun.
    if sun_visible
        && let Some(center) = sun_center(rect, camera, display)
    {
        let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
        // A fixed angular marker belongs to the distant sky, behind the model.
        for (radius, alpha) in [(24., 8), (19., 14), (14., 26)] {
            painter.circle_filled(center, radius, Color32::from_rgba_unmultiplied(255, 207, 90, alpha));
        }
        painter.circle_filled(center, 9., Color32::from_rgb(255, 222, 115));
        painter.circle_filled(center, 6., Color32::from_rgb(255, 245, 194));
    }
    let horizon = horizon_fraction(camera);
    if (display.sky || display.ground) && (0. ..=1.).contains(&horizon) {
        let [r, g, b] = display.horizon_color;
        painter.hline(
            rect.x_range(),
            rect.top() + rect.height() * horizon as f32,
            egui::Stroke::new(1., Color32::from_rgb(r, g, b)),
        );
    }
}

/// A soft light behind the model that falls off toward the edges. The mesh has
/// a small fixed size, whatever the viewport or the model.
fn glow(rect: Rect, center: Color32, edge: Color32) -> egui::Mesh {
    const COLUMNS: u32 = 16;
    const ROWS: u32 = 12;
    let mut mesh = egui::Mesh::default();
    for row in 0..=ROWS {
        for column in 0..=COLUMNS {
            let at = egui::vec2(column as f32 / COLUMNS as f32, row as f32 / ROWS as f32);
            // An ellipse centered above the middle, wider than it is tall.
            let distance = egui::vec2((at.x - 0.5) / 1.2, (at.y - 0.35) / 0.9).length();
            mesh.colored_vertex(
                rect.min + at * rect.size(),
                center.lerp_to_gamma(edge, distance.min(1.)),
            );
        }
    }
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let i = row * (COLUMNS + 1) + column;
            mesh.add_triangle(i, i + 1, i + COLUMNS + 1);
            mesh.add_triangle(i + 1, i + COLUMNS + 2, i + COLUMNS + 1);
        }
    }
    mesh
}

// The sun is at infinity: panning and camera distance cannot move it. Use the
// same world-space light direction as shadow casting, projected into the sky.
fn sun_center(rect: Rect, camera: &Camera, display: &DisplaySettings) -> Option<egui::Pos2> {
    let angle = display.sun_angle.to_radians();
    let elevation = display.sun_elevation.to_radians();
    let light = benchup_core::DVec3::new(
        angle.cos() * elevation.cos(),
        angle.sin() * elevation.cos(),
        elevation.sin(),
    );
    let forward = benchup_core::DVec3::new(
        -camera.pitch.cos() * camera.yaw.cos(),
        -camera.pitch.cos() * camera.yaw.sin(),
        -camera.pitch.sin(),
    );
    let depth = light.dot(forward);
    if depth <= 1e-6 { return None; }
    let scale = rect.height() as f64 / (2. * (camera.fov * 0.5).tan());
    let center = rect.center() + egui::vec2(
        (light.dot(camera.right()) * scale / depth) as f32,
        (-light.dot(camera.up()) * scale / depth) as f32,
    );
    (center.is_finite() && rect.expand(24.).contains(center)).then_some(center)
}

fn horizon_fraction(camera: &Camera) -> f64 {
    if camera.projection == Projection::Parallel {
        return if camera.pitch < 0. {
            f64::INFINITY
        } else {
            f64::NEG_INFINITY
        };
    }
    // With no camera roll, the Z component of an unnormalized camera ray is
    // constant across each row. Its zero gives the true world-space horizon.
    (1. - camera.pitch.tan() / (camera.fov * 0.5).tan()) * 0.5
}

fn backdrop(rect: Rect, camera: &Camera, display: &DisplaySettings, dark: bool) -> egui::Mesh {
    if camera.projection == Projection::Parallel {
        let sky = camera.pitch < 0.;
        let rgb = if sky && display.sky {
            display.sky_color
        } else if !sky && display.ground {
            display.ground_color
        } else {
            display.background
        };
        let color = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        let mut mesh = egui::Mesh::default();
        for pos in [
            rect.left_top(),
            rect.right_top(),
            rect.left_bottom(),
            rect.right_bottom(),
        ] {
            mesh.colored_vertex(pos, color);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 3, 2);
        return mesh;
    }
    let horizon = horizon_fraction(camera);
    let elevation_span = 2. * camera.pitch.cos() * (camera.fov * 0.5).tan();
    // Reach the sky color above the horizon, independently of pan and zoom.
    let blue = horizon - 0.45 / elevation_span;
    let sky_base = if dark {
        display.horizon_color
    } else {
        [255; 3]
    };
    let mut rows = vec![0., 1.];
    for y in [horizon, blue] {
        if y > 0. && y < 1. {
            rows.push(y);
        }
    }
    rows.sort_by(f64::total_cmp);
    let mut mesh = egui::Mesh::default();
    for band in rows.windows(2) {
        let sky = (band[0] + band[1]) * 0.5 <= horizon;
        let enabled = if sky { display.sky } else { display.ground };
        for &y in band {
            let [r, g, b] = if !enabled {
                display.background
            } else if sky {
                let amount = ((horizon - y) * elevation_span / 0.45).clamp(0., 1.);
                std::array::from_fn(|i| {
                    let base = f64::from(sky_base[i]);
                    (base + (f64::from(display.sky_color[i]) - base) * amount).round() as u8
                })
            } else {
                display.ground_color
            };
            let color = Color32::from_rgb(r, g, b);
            let screen_y = rect.top() + rect.height() * y as f32;
            mesh.colored_vertex(egui::pos2(rect.left(), screen_y), color);
            mesh.colored_vertex(egui::pos2(rect.right(), screen_y), color);
        }
        let i = mesh.vertices.len() as u32 - 4;
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i + 1, i + 3, i + 2);
    }
    mesh
}

pub fn controls(ui: &mut egui::Ui, display: &mut DisplaySettings) {
    ui.horizontal_wrapped(|ui| {
        ui.radio_value(
            &mut display.environment_horizon,
            false,
            tr!("environment.plain"),
        );
        ui.radio_value(
            &mut display.environment_horizon,
            true,
            tr!("environment.sky_and_ground"),
        );
    });
    let mut themed = for_theme(display, Appearance::for_ui(ui));
    ui.separator();
    let mut table =
        InspectorTable::new(ui.available_width(), [Column::flex(1.), Column::flex(1.)]).centered();
    for (row, label) in [tr!("environment.sky"), tr!("environment.ground"), tr!("environment.horizon"), tr!("environment.background")]
        .into_iter()
        .enumerate()
    {
        if row < 3 && !display.environment_horizon {
            continue;
        }
        table.row(ui, ("environment_colors", row), |column, ui| {
            if column == 0 {
                match row {
                    0 => {
                        ui.control_checkbox(&mut display.sky, label);
                    }
                    1 => {
                        ui.control_checkbox(&mut display.ground, label);
                    }
                    _ => {
                        ui.text_label(label);
                    }
                }
            } else {
                // Color wells use exact sizing rather than layout justification.
                ui.spacing_mut().interact_size.x = ui.available_width();
                match row {
                    0 => {
                        ui.add_enabled_ui(display.sky, |ui| {
                            if ui.color_edit_button_srgb(&mut themed.sky_color).changed() {
                                display.sky_color = themed.sky_color;
                            }
                        });
                    }
                    1 => {
                        ui.add_enabled_ui(display.ground, |ui| {
                            if ui
                                .color_edit_button_srgb(&mut themed.ground_color)
                                .changed()
                            {
                                display.ground_color = themed.ground_color;
                            }
                        });
                    }
                    2 => {
                        ui.add_enabled_ui(display.sky || display.ground, |ui| {
                            if ui
                                .color_edit_button_srgb(&mut themed.horizon_color)
                                .changed()
                            {
                                display.horizon_color = themed.horizon_color;
                            }
                        });
                    }
                    _ => {
                        background_control(ui, display);
                    }
                }
            }
        });
    }
    if ui
        .add_sized(
            egui::vec2(ui.available_width(), ui.spacing().interact_size.y),
            egui::Button::new(tr!("environment.reset_environment_colors")),
        )
        .clicked()
    {
        let defaults = DisplaySettings::default();
        display.sky_color = defaults.sky_color;
        display.ground_color = defaults.ground_color;
        display.horizon_color = defaults.horizon_color;
        display.background = defaults.background;
    }
}

pub fn background_control(ui: &mut egui::Ui, display: &mut DisplaySettings) -> egui::Response {
    let mut background = for_theme(display, Appearance::for_ui(ui)).background;
    let response = ui.color_edit_button_srgb(&mut background);
    if response.changed() {
        display.background = background;
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt as _;
    use benchup_core::{DVec2, DVec3, Document};

    #[test]
    fn sun_tracks_light_direction_and_camera_rotation_but_not_pan_or_distance() {
        let rect = Rect::from_min_size(egui::pos2(20., 50.), egui::vec2(900., 600.));
        let display = DisplaySettings { shadows: true, sun_angle: 0., sun_elevation: 45., ..Default::default() };
        let camera = Camera { yaw: std::f64::consts::PI, pitch: -45_f64.to_radians(), ..Default::default() };
        let center = sun_center(rect, &camera, &display).unwrap();
        assert!(center.distance(rect.center()) < 0.01);
        let mut moved = camera.clone();
        moved.target = DVec3::new(100., 200., 300.);
        moved.distance *= 10.;
        assert_eq!(sun_center(rect, &moved, &display), Some(center));
        moved.yaw += 0.1;
        assert!(sun_center(rect, &moved, &display).unwrap().distance(center) > 10.);
        moved.yaw = 0.;
        moved.pitch = 45_f64.to_radians();
        assert!(sun_center(rect, &moved, &display).is_none());
    }

    #[test]
    fn horizon_matches_camera_rays_and_stays_fixed_when_panning_or_zooming() {
        let rect = Rect::from_min_size(egui::pos2(20., 50.), egui::vec2(900., 600.));
        for pitch in [-1.5, -0.2, 0., 0.2, 0.62, 1.5] {
            let camera = Camera {
                pitch,
                ..Default::default()
            };
            let mesh = backdrop(rect, &camera, &DisplaySettings::default(), false);
            assert!(mesh.is_valid());
            assert_eq!(mesh.vertices.first().unwrap().pos, rect.left_top());
            assert_eq!(mesh.vertices.last().unwrap().pos, rect.right_bottom());
            for band in mesh.vertices.chunks_exact(4) {
                for row in band.chunks_exact(2) {
                    assert_eq!(row[0].pos.y, row[1].pos.y);
                    assert_eq!(row[0].color, row[1].color);
                }
                let y = (band[0].pos.y + band[2].pos.y) * 0.5 - rect.top();
                let ray = camera.ray(DVec2::new(450., y as f64), DVec2::new(900., 600.));
                if ray.direction.z < 0. {
                    assert!(band.iter().all(|v| v.color == band[0].color));
                }
            }
            for bands in mesh.vertices.chunks_exact(4).collect::<Vec<_>>().windows(2) {
                assert_eq!(bands[0][2].pos, bands[1][0].pos);
                if bands[0][2].color != bands[1][0].color {
                    assert_eq!(bands[0][2].color, Color32::WHITE);
                    let y = (bands[0][2].pos.y - rect.top()) as f64;
                    let ray = camera.ray(DVec2::new(450., y), DVec2::new(900., 600.));
                    assert!(ray.direction.z.abs() < 1e-6);
                }
            }
            let moved = Camera {
                target: DVec3::new(100., -300., 50.),
                distance: 200.,
                yaw: 1.7,
                ..camera
            };
            assert_eq!(
                mesh.vertices,
                backdrop(rect, &moved, &DisplaySettings::default(), false).vertices
            );
        }
    }

    #[test]
    fn parallel_backdrop_is_uniform_and_field_of_view_matches_perspective_horizon() {
        let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 600.));
        let display = DisplaySettings::default();
        for standard in benchup_core::StandardView::ALL {
            let mut camera = Camera {
                projection: Projection::Parallel,
                ..Camera::default()
            };
            camera.set_standard_view(standard);
            let mesh = backdrop(rect, &camera, &display, false);
            assert!(mesh.is_valid());
            assert!(
                mesh.vertices
                    .iter()
                    .all(|v| v.pos.is_finite() && v.color == mesh.vertices[0].color)
            );
            assert!(!horizon_fraction(&camera).is_finite());
        }
        for degrees in [15_f64, 45., 100.] {
            let camera = Camera {
                pitch: 0.1,
                fov: degrees.to_radians(),
                ..Camera::default()
            };
            let horizon = horizon_fraction(&camera);
            let ray = camera.ray(DVec2::new(400., horizon * 600.), DVec2::new(800., 600.));
            assert!(ray.direction.z.abs() < 1e-6);
        }
    }

    #[test]
    fn disabled_hemispheres_use_the_flat_background_throughout() {
        let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 600.));
        let camera = Camera {
            pitch: 0.,
            ..Default::default()
        };
        for (sky, ground) in [(false, true), (true, false), (false, false)] {
            let display = DisplaySettings {
                environment_horizon: true,
                sky,
                ground,
                ..Default::default()
            };
            let [r, g, b] = display.background;
            let background = Color32::from_rgb(r, g, b);
            let mesh = backdrop(rect, &camera, &display, false);
            for band in mesh.vertices.chunks_exact(4) {
                let upper = (band[0].pos.y + band[2].pos.y) * 0.5 < rect.center().y;
                if (upper && !sky) || (!upper && !ground) {
                    assert!(band.iter().all(|v| v.color == background));
                }
            }
        }
    }

    #[test]
    fn environment_settings_round_trip_and_older_projects_get_defaults() {
        let mut doc = Document::default();
        assert!(!doc.display.environment_horizon);
        doc.display.environment_horizon = true;
        doc.display.ground_color = [100, 120, 80];
        doc.display.horizon_color = [240, 230, 210];
        doc.display.sky = false;
        let json = serde_json::to_string(&doc).unwrap();
        assert_eq!(Document::from_json(&json).unwrap().display, doc.display);
        let mut old = serde_json::to_value(&doc).unwrap();
        for field in [
            "environment_horizon",
            "ground",
            "sky",
            "ground_color",
            "sky_color",
            "horizon_color",
        ] {
            old["display"].as_object_mut().unwrap().remove(field);
        }
        let restored = Document::from_json(&old.to_string()).unwrap();
        assert!(!restored.display.environment_horizon);
        assert!(restored.display.sky && restored.display.ground);
        assert_eq!(
            restored.display.ground_color,
            DisplaySettings::default().ground_color
        );
    }

    #[test]
    fn workshop_changes_only_a_background_the_user_has_not_chosen() {
        use crate::color_theme::ColorTheme::Workshop;
        let themed = |display: &DisplaySettings, dark| {
            for_theme(display, Appearance { theme: Workshop, dark })
        };
        let mut display = DisplaySettings::default();
        assert_eq!(themed(&display, false).background, [245, 244, 241]);
        assert_eq!(themed(&display, true).background, [31, 30, 26]);
        for dark in [false, true] {
            let expected = DisplaySettings {
                background: themed(&display, dark).background,
                ..for_theme(&display, dark)
            };
            assert_eq!(themed(&display, dark), expected);
        }
        display.background = [97, 111, 105];
        for dark in [false, true] {
            assert_eq!(themed(&display, dark).background, display.background);
        }
    }

    #[test]
    fn plain_background_updates_saved_defaults_and_preserves_custom_colors() {
        let mut display = DisplaySettings::default();
        for background in [display.background, [244; 3], [240, 242, 234]] {
            display.background = background;
            assert_eq!(for_theme(&display, false).background, [244, 243, 241]);
            assert_eq!(for_theme(&display, true).background, [32; 3]);
        }
        display.background = [97, 111, 105];
        for dark in [false, true] {
            assert_eq!(for_theme(&display, dark).background, display.background);
        }
    }

    #[test]
    fn plain_mode_paints_only_the_background_even_with_shadows_enabled() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(egui::pos2(20., 50.), egui::vec2(800., 600.));
        let camera = Camera {
            yaw: std::f64::consts::PI,
            pitch: 0.,
            ..Default::default()
        };
        let display = DisplaySettings {
            shadows: true,
            sun_angle: 0.,
            sun_elevation: 5.,
            ..Default::default()
        };
        let output = ctx.run_test_ui(
            egui::RawInput {
                screen_rect: Some(rect.expand(20.)),
                ..Default::default()
            },
            |ui| {
                let painter = ui.painter().with_clip_rect(rect);
                paint(&painter, rect, &camera, &display, false, true);
            },
        );
        let mut backdrop = output.shapes.iter().filter(|shape| shape.clip_rect == rect);
        assert!(matches!(
            backdrop.next().map(|shape| &shape.shape),
            Some(egui::Shape::Rect(fill)) if fill.rect == rect && fill.fill == Color32::from_rgb(244, 243, 241)
        ));
        assert!(backdrop.next().is_none());
    }

    #[test]
    fn workshop_lights_the_default_background_and_leaves_other_backgrounds_flat() {
        use crate::color_theme::ColorTheme;
        let rect = Rect::from_min_size(egui::pos2(20., 50.), egui::vec2(800., 600.));
        let background = |display: &DisplaySettings, appearance: Appearance| {
            let display = for_theme(display, appearance);
            let output = egui::Context::default().run_test_ui(Default::default(), |ui| {
                let painter = ui.painter().with_clip_rect(rect);
                paint(&painter, rect, &Camera::default(), &display, appearance, false);
            });
            let mut shapes = output.shapes.into_iter().filter(|shape| shape.clip_rect == rect);
            let shape = shapes.next().unwrap().shape;
            assert!(shapes.next().is_none());
            shape
        };
        let plain = DisplaySettings::default();
        for dark in [false, true] {
            let workshop = Appearance { theme: ColorTheme::Workshop, dark };
            let egui::Shape::Mesh(mesh) = background(&plain, workshop) else {
                panic!("The default background must be a mesh");
            };
            assert_eq!(mesh.calc_bounds(), rect);
            assert!(mesh.is_valid());
            let brightness = |at: egui::Pos2| {
                let nearest = mesh
                    .vertices
                    .iter()
                    .min_by(|a, b| a.pos.distance(at).total_cmp(&b.pos.distance(at)));
                nearest.unwrap().color.intensity()
            };
            let light = brightness(rect.min + rect.size() * egui::vec2(0.5, 0.35));
            for corner in [rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom()] {
                assert!(brightness(corner) < light);
            }
            // Fog blends into one color, and a chosen color is painted as it is.
            let fog = DisplaySettings { fog: true, ..plain.clone() };
            let custom = DisplaySettings { background: [97, 111, 105], ..plain.clone() };
            for (display, appearance) in [
                (&fog, workshop),
                (&custom, workshop),
                (&plain, Appearance { theme: ColorTheme::BenchUp, dark }),
            ] {
                let expected = for_theme(display, appearance).background;
                assert!(matches!(
                    background(display, appearance),
                    egui::Shape::Rect(fill) if fill.fill == Color32::from_rgb(expected[0], expected[1], expected[2])
                ));
            }
        }
    }
}

/// Keep the sun's direction discoverable when the sky itself is outside the view.
pub(crate) fn paint_sun_hint(painter: &egui::Painter, rect: Rect, camera: &Camera, display: &DisplaySettings) {
    let Some((center, direction)) = sun_hint_position(rect, camera, display) else { return; };
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    painter.circle_filled(center, 14., Color32::from_black_alpha(120));
    crate::icons::line_icon(&painter, center, "sun", Color32::from_rgb(255, 222, 115));
    painter.arrow(center + direction * 15., direction * 7., egui::Stroke::new(1.5, Color32::from_rgb(255, 222, 115)));
}

fn sun_hint_position(rect: Rect, camera: &Camera, display: &DisplaySettings) -> Option<(egui::Pos2, egui::Vec2)> {
    if !display.environment_horizon
        || !display.shadows
        || sun_center(rect, camera, display).is_some_and(|center| rect.contains(center))
    {
        return None;
    }
    let angle = display.sun_angle.to_radians();
    let elevation = display.sun_elevation.to_radians();
    let light = benchup_core::DVec3::new(angle.cos() * elevation.cos(), angle.sin() * elevation.cos(), elevation.sin());
    let mut direction = egui::vec2(light.dot(camera.right()) as f32, -light.dot(camera.up()) as f32);
    if direction.length_sq() < 1e-8 { direction = egui::vec2(0., -1.); }
    direction = direction.normalized();
    let half = (rect.size() * 0.5 - egui::Vec2::splat(26.)).max(egui::Vec2::splat(1.));
    let distance = (half.x / direction.x.abs()).min(half.y / direction.y.abs());
    Some((rect.center() + direction * distance, direction))
}

#[cfg(test)]
mod sun_hint_tests {
    use super::*;
    #[test]
    fn sun_stays_discoverable_during_normal_orbits_and_hides_when_disabled() {
        let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 600.));
        let mut display = DisplaySettings { shadows: true, ..Default::default() };
        assert!(sun_hint_position(rect, &Camera::default(), &display).is_none());
        display.environment_horizon = true;
        for yaw in [-3., -1.5, 0., 1.5, 3.] {
            let camera = Camera { yaw, ..Default::default() };
            let (center, direction) = sun_hint_position(rect, &camera, &display).unwrap();
            assert!(rect.shrink(24.).contains(center));
            assert!((direction.length() - 1.).abs() < 0.001);
        }
        let camera = Camera {
            yaw: display.sun_angle.to_radians() + std::f64::consts::PI,
            pitch: -display.sun_elevation.to_radians(), ..Default::default()
        };
        assert!(sun_hint_position(rect, &camera, &display).is_none());
        display.shadows = false;
        assert!(sun_hint_position(rect, &Camera::default(), &display).is_none());
    }
}
