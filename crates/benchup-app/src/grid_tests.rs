use super::*;

fn projected_grid(camera: &Camera, size: DVec2) -> Vec<grid::GridLine> {
    grid::visible_lines(
        camera,
        &benchup_core::DisplaySettings {
            grid_fade_beyond_model: false,
            ..Default::default()
        },
        size,
        None,
    )
}

#[test]
fn empty_grid_fades_to_a_three_square_meter_footprint() {
    let camera = Camera {
        pitch: std::f64::consts::FRAC_PI_2,
        projection: benchup_core::Projection::Parallel,
        distance: 4.,
        ..Default::default()
    };
    let size = DVec2::new(800., 600.);
    let lines = grid::visible_lines(&camera, &Default::default(), size, None);
    let outer_half_extent = 3_f64.sqrt() * 0.5;
    let mut low = DVec2::splat(f64::INFINITY);
    let mut high = DVec2::splat(f64::NEG_INFINITY);
    let mut saw_fade = false;
    for line in lines {
        for (pixel, alpha) in line.points.into_iter().zip(line.opacity) {
            let point = camera.ray(pixel, size).plane_z(0.).unwrap().truncate();
            low = low.min(point);
            high = high.max(point);
            let expected = (2. * (1. - point.abs().max_element() / outer_half_extent))
                .clamp(0., 1.) as f32;
            assert!((alpha - expected).abs() < 1e-5);
            saw_fade |= (0.1..0.9).contains(&alpha);
        }
    }
    assert!(saw_fade);
    assert!(low.distance(DVec2::splat(-outer_half_extent)) < 1e-6);
    assert!(high.distance(DVec2::splat(outer_half_extent)) < 1e-6);
}

#[test]
fn grid_fade_has_a_minimum_width_along_each_model_axis() {
    let center = DVec3::new(2., -1., 0.);
    let camera = Camera {
        pitch: std::f64::consts::FRAC_PI_2,
        projection: benchup_core::Projection::Parallel,
        distance: 4.,
        target: center,
        ..Default::default()
    };
    let display = benchup_core::DisplaySettings {
        grid_auto_size: false,
        grid_spacing: 0.2,
        ..Default::default()
    };
    let size = DVec2::new(800., 600.);
    let minimum = 3_f64.sqrt() / 4.;
    for (model_half_width, fade_half_width) in [(0.04, minimum), (0.7, 0.7)] {
        let half_extent = DVec3::new(model_half_width, 0.02, 0.3);
        let bounds = Some((center - half_extent, center + half_extent));
        let fade_extent = DVec2::new(fade_half_width, minimum);
        let mut max_extent = DVec2::ZERO;
        let mut saw_fade = false;
        for line in grid::visible_lines(&camera, &display, size, bounds) {
            for (pixel, alpha) in line.points.into_iter().zip(line.opacity) {
                let offset = (camera.ray(pixel, size).plane_z(0.).unwrap() - center)
                    .truncate()
                    .abs();
                max_extent = max_extent.max(offset);
                let expected = (2. - (offset / fade_extent).max_element()).clamp(0., 1.);
                assert!((f64::from(alpha) - expected).abs() < 1e-5);
                saw_fade |= (0.1..0.9).contains(&alpha);
            }
        }
        assert!(saw_fade);
        assert!(max_extent.distance(2. * fade_extent) < 1e-6);
    }
}

#[test]
fn grid_fade_tracks_the_visible_footprint_and_ends_at_twice_its_size() {
    let size = DVec2::new(1200., 900.);
    let center = DVec3::new(11., -7., 0.);
    let half_extent = DVec3::new(3., 2., 1.);
    let bounds = Some((center - half_extent, center + half_extent));
    let display = benchup_core::DisplaySettings {
        grid_auto_size: false,
        grid_spacing: 2.,
        ..Default::default()
    };
    for projection in [
        benchup_core::Projection::Parallel,
        benchup_core::Projection::Perspective,
    ] {
        for pitch in [std::f64::consts::FRAC_PI_2, 0.62] {
            let camera = Camera {
                projection,
                pitch,
                distance: 35.,
                yaw: 0.3,
                target: center,
                ..Default::default()
            };
            let mut saw_opaque = false;
            let mut saw_fade = false;
            let mut saw_outer_boundary = false;
            for line in grid::visible_lines(&camera, &display, size, bounds) {
                for (pixel, alpha) in line.points.into_iter().zip(line.opacity) {
                    let p = camera.ray(pixel, size).plane_z(0.).unwrap();
                    let distance = ((p - center) / half_extent).truncate().abs().max_element();
                    assert!(distance <= 2. + 1e-7);
                    let expected = (2. - distance).clamp(0., 1.) as f32;
                    assert!((alpha - expected).abs() < 1e-5);
                    saw_opaque |= distance <= 1. + 1e-7;
                    saw_fade |= (0.1..0.9).contains(&alpha);
                    saw_outer_boundary |= (distance - 2.).abs() < 1e-7;
                }
            }
            assert!(saw_opaque && saw_fade && saw_outer_boundary);
        }
    }
}

#[test]
fn grid_bounds_are_invalidated_when_a_part_is_hidden() {
    let mut model = benchup_core::Model::default();
    model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    let outer = model
        .add_edge(DVec3::splat(10.), DVec3::splat(20.))
        .unwrap();
    let group = model
        .make_object(&BTreeSet::from([outer]), false, "Outer")
        .unwrap();
    let mut snapshot = renderer::ModelSnapshot::default();
    snapshot.update(&model);
    assert_eq!(
        snapshot.visible_bounds(),
        Some((DVec3::ZERO, DVec3::splat(20.)))
    );

    model.hidden.insert(group);
    snapshot.update(&model);
    assert_eq!(snapshot.visible_bounds(), Some((DVec3::ZERO, DVec3::X)));
}

#[test]
fn finite_grid_bounds_remain_centered_on_world_origin_during_navigation() {
    let size = DVec2::new(2400., 1800.);
    let display = benchup_core::DisplaySettings {
        grid_infinite: false,
        grid_fade_beyond_model: false,
        grid_max_length: 8.,
        grid_auto_size: false,
        grid_spacing: 2.,
        ..Default::default()
    };
    for projection in [
        benchup_core::Projection::Perspective,
        benchup_core::Projection::Parallel,
    ] {
        for distance in [30., 60.] {
            for yaw in [0., std::f64::consts::FRAC_PI_4, -0.9] {
                let camera = Camera {
                    distance,
                    yaw,
                    projection,
                    target: DVec3::new(1., -1., 0.),
                    ..Default::default()
                };
                let lines = grid::visible_lines(&camera, &display, size, None);
                assert!(!lines.is_empty());
                let mut lo = DVec2::splat(f64::INFINITY);
                let mut hi = DVec2::splat(f64::NEG_INFINITY);
                for line in lines {
                    assert_eq!(line.opacity, [1., 1.]);
                    for pixel in line.points {
                        let point = camera.ray(pixel, size).plane_z(0.).unwrap().truncate();
                        assert!(point.abs().max_element() <= 4. + 1e-6);
                        lo = lo.min(point);
                        hi = hi.max(point);
                    }
                }
                assert!(lo.distance(DVec2::splat(-4.)) < 1e-6);
                assert!(hi.distance(DVec2::splat(4.)) < 1e-6);
            }
        }
    }
}

#[test]
fn rendered_grid_fades_continuously_over_the_whole_origin_to_horizon_interval() {
    let size = DVec2::new(1200., 900.);
    for yaw in [
        0.,
        std::f64::consts::FRAC_PI_4,
        -std::f64::consts::FRAC_PI_4,
    ] {
        let camera = Camera {
            yaw,
            pitch: 0.3,
            ..Default::default()
        };
        let lines = projected_grid(&camera, size);
        assert!(lines.len() < 100000);
        let origin_y = camera.project(DVec3::ZERO, size).unwrap().y;
        let focal = size.y / (2. * (camera.fov * 0.5).tan());
        let horizon_y = size.y * 0.5 - focal * camera.pitch.tan();
        let mut previous = 1_f32;
        // Sample every percent of the visible fade, including its opaque end.
        // Only the final two percent are allowed to fall below density/contrast
        // visibility; the analytic fade itself reaches zero exactly at infinity.
        for sample in 0..=98 {
            let progress = sample as f64 / 100.;
            let y = origin_y + (horizon_y - origin_y) * progress;
            let expected = (1. - progress) as f32;
            let mut brightest = 0_f32;
            for line in &lines {
                let [a, b] = line.points;
                if (b.y - a.y).abs() < 1e-6 {
                    continue;
                }
                let t = (y - a.y) / (b.y - a.y);
                if (-1e-7..=1.0000001).contains(&t) {
                    let alpha = line.opacity[0] + (line.opacity[1] - line.opacity[0]) * t as f32;
                    assert!(alpha <= expected + 1e-5);
                    brightest = brightest.max(alpha);
                }
            }
            assert!(
                (brightest - expected).abs() < 0.005,
                "Fade disappeared early: yaw={yaw}, progress={progress}, alpha={brightest}, expected={expected}"
            );
            assert!(brightest <= previous + 1e-5);
            assert!(previous - brightest < 0.015);
            previous = brightest;
        }
        assert!(
            lines
                .iter()
                .all(|line| line.points.iter().all(|p| p.y > horizon_y))
        );
    }
}

#[test]
fn horizon_fade_is_uniform_across_the_viewport_and_during_rotation() {
    let size = DVec2::new(1200., 900.);
    let mut references = std::collections::BTreeMap::<usize, f32>::new();
    for yaw in [
        0.,
        std::f64::consts::FRAC_PI_8,
        std::f64::consts::FRAC_PI_4,
        std::f64::consts::FRAC_PI_2,
        -std::f64::consts::FRAC_PI_4,
    ] {
        let camera = Camera {
            yaw,
            pitch: 0.3,
            ..Default::default()
        };
        let eye = camera.eye();
        let forward = (camera.target - eye).normalize();
        // A horizontal screen row in the middle of the distant fade. Rotate
        // the lattice under it; neither family may extend further at the sides.
        let depth = 100.;
        let along_ground = DVec3::new(forward.x, forward.y, 0.).normalize();
        let point = eye - DVec3::Z * eye.z
            + along_ground * ((depth - eye.z * camera.pitch.sin()) / camera.pitch.cos());
        let y = camera.project(point, size).unwrap().y;
        let mut samples = Vec::new();
        for line in projected_grid(&camera, size).iter().filter(|l| l.major) {
            let [a, b] = line.points;
            if (b.y - a.y).abs() < 1e-6 {
                continue;
            }
            let t = (y - a.y) / (b.y - a.y);
            if (0. ..=1.).contains(&t) {
                samples.push((
                    line.level,
                    line.opacity[0] + (line.opacity[1] - line.opacity[0]) * t as f32,
                ));
            }
        }
        assert!(samples.len() > 5);
        for (level, alpha) in samples {
            assert!(
                alpha > 0.05 && alpha < 0.95,
                "Expected visible fade: {alpha}"
            );
            let expected = *references.entry(level).or_insert(alpha);
            assert!(
                (alpha - expected).abs() < 0.005,
                "Direction-dependent horizon fade at yaw {yaw}: {alpha} versus {expected}"
            );
        }
    }
}

#[test]
fn grid_lattice_and_major_indices_stay_anchored_during_orbit_pan_and_zoom() {
    let size = DVec2::new(1200., 900.);
    for projection in [
        benchup_core::Projection::Perspective,
        benchup_core::Projection::Parallel,
    ] {
        let mut camera = Camera {
            projection,
            ..Default::default()
        };
        for delta in [DVec2::ZERO, DVec2::new(20., 10.), DVec2::new(-40., -20.)] {
            camera.orbit_around(delta, DVec3::new(1., 2., 0.));
            camera.pan(DVec2::new(10., -5.), size.y);
            let spacing = grid::configured_spacing(&camera, &Default::default());
            let lines = projected_grid(&camera, size);
            for index in [-5, -1, 0, 1, 5] {
                let p = DVec3::new(index as f64 * spacing, 0.37 * spacing, 0.);
                let screen = camera.project(p, size).unwrap();
                let direction = camera.project(p + DVec3::Y * spacing, size).unwrap() - screen;
                assert!(
                    lines.iter().any(|line| {
                        let [a, b] = line.points;
                        let d = b - a;
                        line.major == (index % 5 == 0)
                            && d.perp_dot(direction).abs() < 1e-5 * d.length() * direction.length()
                            && d.perp_dot(screen - a).abs() / d.length() < 1e-5
                            && (screen - a).dot(d) >= -1e-5
                            && (screen - b).dot(d) <= 1e-5
                    }),
                    "Missing world lattice line {index}"
                );
            }
        }
        let before = grid::configured_spacing(&camera, &Default::default());
        camera.zoom(800., size * 0.5, size);
        assert!(grid::configured_spacing(&camera, &Default::default()) < before);
    }
}

#[test]
fn imperial_grid_renders_clean_major_and_minor_intervals() {
    use benchup_core::{LengthFormat, LengthUnit};

    let inch = LengthUnit::Inches.factor();
    let size = DVec2::new(1200., 900.);
    for (automatic, distance, minor_inches, major_inches, snap_inches) in [
        (true, 0.05, 0.25, 1., 0.25),
        (true, 2., 3., 12., 3.),
        (true, 30., 60., 120., 60.),
        (false, 2., 3., 12., 12.),
        (false, 4., 3., 12., 12.),
    ] {
        let mut camera = Camera {
            distance,
            projection: benchup_core::Projection::Parallel,
            ..Default::default()
        };
        camera.set_standard_view(benchup_core::StandardView::Top);
        let mut display = benchup_core::DisplaySettings {
            grid_auto_size: automatic,
            grid_spacing: 12. * inch,
            grid_fade_beyond_model: false,
            ..Default::default()
        };
        display.units.length = LengthUnit::Inches;
        display.units.length_format = LengthFormat::Fractional;
        display.units.fraction_denominator = 4;
        let lines = grid::visible_lines(&camera, &display, size, None);
        for (spacing, major) in [(minor_inches, false), (major_inches, true)] {
            for coordinate in [-spacing, spacing] {
                let x = camera
                    .project(DVec3::X * coordinate * inch, size)
                    .unwrap()
                    .x;
                assert!(
                    lines.iter().any(|line| {
                        line.major == major && line.points.iter().all(|p| (p.x - x).abs() < 1e-6)
                    }),
                    "Missing grid line at {coordinate} inches (automatic={automatic}, distance={distance})"
                );
            }
        }
        assert!((grid::configured_spacing(&camera, &display) / inch - snap_inches).abs() < 1e-9);
    }
}

#[test]
fn grid_covers_wide_viewport_without_a_world_rectangle() {
    let mut camera = Camera::default();
    camera.set_standard_view(benchup_core::StandardView::Top);
    let size = DVec2::new(3000., 600.);
    let lines = projected_grid(&camera, size);
    assert!(!lines.is_empty());
    // Every top-view line crosses opposite viewport edges, even beyond the
    // old 35-spacing square and after a large world-space pan.
    for target in [DVec3::ZERO, DVec3::new(10000.3, -9000.7, 0.)] {
        camera.target = target;
        for line in projected_grid(&camera, size) {
            for p in line.points {
                let edge =
                    p.x.abs()
                        .min((p.x - size.x).abs())
                        .min(p.y.abs())
                        .min((p.y - size.y).abs());
                assert!(edge < 1e-5, "Interior grid endpoint: {p:?}");
            }
        }
    }
}

#[test]
fn grid_projection_is_finite_bounded_and_fades_near_the_horizon() {
    let size = DVec2::new(1200., 900.);
    for projection in [
        benchup_core::Projection::Perspective,
        benchup_core::Projection::Parallel,
    ] {
        for pitch in [0., 0.000001, 0.05, 0.62, -0.62, std::f64::consts::FRAC_PI_2] {
            let camera = Camera {
                projection,
                pitch,
                ..Default::default()
            };
            let lines = projected_grid(&camera, size);
            assert!(lines.len() < 100000);
            for line in &lines {
                for p in line.points {
                    assert!(p.is_finite());
                    assert!(p.x >= -1e-4 && p.x <= size.x + 1e-4);
                    assert!(p.y >= -1e-4 && p.y <= size.y + 1e-4);
                }
                assert!(line.opacity.iter().all(|a| (0. ..=1.).contains(a)));
                assert_ne!(line.opacity, [0., 0.]);
            }
            if projection == benchup_core::Projection::Perspective && pitch == 0.05 {
                assert!(
                    lines
                        .iter()
                        .any(|l| l.opacity.iter().any(|&a| a > 0. && a < 1.))
                );
            }
        }
    }
}

#[test]
fn fixed_subpixel_grid_is_culled_without_changing_snap_spacing() {
    let camera = Camera {
        distance: 1e6,
        ..Default::default()
    };
    let display = benchup_core::DisplaySettings {
        grid_auto_size: false,
        grid_spacing: 0.000001,
        ..Default::default()
    };
    assert_eq!(grid::configured_spacing(&camera, &display), 0.000001);
    assert!(grid::visible_lines(&camera, &display, DVec2::new(1200., 900.), None).is_empty());
    assert!(projected_grid(&camera, DVec2::ZERO).is_empty());
}

fn hover(h: &mut Harness, point: DVec3) {
    h.frame(
        vec![egui::Event::PointerMoved(h.at(point))],
        egui::Modifiers::NONE,
    );
}

#[test]
fn grid_snapping_menu_defaults_off_and_toggles_independently() {
    let mut h = Harness::new();
    assert!(!h.app.snap_to_grid);
    let snapping = accessible_control_position(&mut h, tr!("app.snapping"));
    h.click(snapping);
    let output = h.frame(vec![], egui::Modifiers::NONE);
    let checkbox = text_position(&output, "Snap to grid");
    h.click(checkbox);
    assert!(h.app.snap_to_grid);
    assert!(h.app.doc.snap_to_geometry);
    assert!(h.app.doc.snap_to_axes);
    assert!(!h.app.project.modified);
    h.click(checkbox);
    assert!(!h.app.snap_to_grid);
}

#[test]
fn grid_snapping_line_preview_and_commit_use_the_displayed_spacing() {
    use benchup_core::{LengthFormat, LengthUnit};

    let inch = LengthUnit::Inches.factor();
    for (distance, unit, spacing) in [
        (6., LengthUnit::Meters, 0.1),
        (30., LengthUnit::Meters, 1.),
        (300., LengthUnit::Meters, 10.),
        (0.15, LengthUnit::Inches, inch / 4.),
        (2., LengthUnit::Inches, 3. * inch),
        (30., LengthUnit::Feet, 60. * inch),
    ] {
        let mut h = Harness::new();
        h.app.doc.camera.distance = distance;
        h.app.doc.display.units.length = unit;
        h.app.doc.display.units.length_format = LengthFormat::Fractional;
        h.app.doc.snap_to_geometry = false;
        h.app.doc.snap_to_axes = false;
        h.app.set_tool(Tool::Line);
        let target = DVec3::new(2.3, -1.7, 0.) * spacing;
        hover(&mut h, target);
        assert!(h.app.snap.unwrap().point.distance(target) < spacing * 1e-4);
        h.app.snap_to_grid = true;
        hover(&mut h, target);
        let expected = DVec3::new(2., -2., 0.) * spacing;
        assert!(h.app.snap.unwrap().point.distance(expected) < 1e-7);
        h.click(h.at(target));
        assert!(h.app.line_start.unwrap().distance(expected) < 1e-7);
        let end = DVec3::new(-2.2, 1.8, 0.) * spacing;
        hover(&mut h, end);
        let preview = h.app.line_preview_snap().unwrap().point;
        assert!(preview.distance(DVec3::new(-2., 2., 0.) * spacing) < 1e-7);
        h.click(h.at(end));
        let edge = h.app.doc.model.edges.values().next().unwrap();
        let (a, b) = h.app.doc.model.points(edge);
        assert!(a.distance(expected) < 1e-7);
        assert!(b.distance(preview) < 1e-7);
    }
}

#[test]
fn grid_snapping_preserves_object_targets_and_off_grid_axis_anchors() {
    let mut h = Harness::new();
    h.app.snap_to_grid = true;
    h.app.set_tool(Tool::Line);
    let target = DVec3::new(2.3, 1.7, 0.);
    h.app
        .doc
        .model
        .add_edge(target, target + DVec3::X * 2.)
        .unwrap();
    hover(&mut h, target);
    assert_eq!(h.app.snap.unwrap().kind, Inference::Endpoint);
    assert!(h.app.snap.unwrap().point.distance(target) < 1e-7);
    h.click(h.at(target));
    h.app.doc.snap_to_geometry = false;
    h.key(Key::ArrowRight);
    hover(&mut h, target + DVec3::X * 3.1);
    let point = h.app.snap.unwrap().point;
    assert!((point - target).cross(DVec3::X).length() < 1e-7);
    assert!((point.x - 5.).abs() < 1e-7);
}

#[test]
fn grid_combines_with_every_axis_without_moving_off_grid_anchors() {
    let model = benchup_core::Model::default();
    for axis in [Axis::X, Axis::Y, Axis::Z] {
        let direction = axis.vector();
        let anchor = DVec3::new(0.23, 0.37, 0.41);
        for kind in [Inference::Axis(axis), Inference::OnAxis(axis)] {
            for spacing in [0.25, 0.5, 1.] {
                let target = Snap {
                    point: anchor + direction * 2.13,
                    kind,
                };
                let snapped = grid::snap_with_geometry(target, spacing, None, None, &model, None);
                assert_eq!(snapped.kind, kind);
                assert!((snapped.point - anchor).cross(direction).length() < 1e-7);
                let value = snapped.point.dot(direction) / spacing;
                assert!((value - value.round()).abs() < 1e-7);
            }
        }
    }
}

#[test]
fn grid_combines_edge_face_axis_and_plane_constraints() {
    let mut h = Harness::new();
    let face = modeling_rectangle(&mut h);
    let model = &h.app.doc.model;
    let target = Snap {
        point: DVec3::new(2.3, 1.7, 0.),
        kind: Inference::OnFace,
    };
    let quantize = |plane, axis| grid::snap_with_geometry(target, 1., plane, axis, model, None);
    assert_eq!(quantize(None, None).point, DVec3::new(2., 2., 0.));
    assert_eq!(quantize(None, Some(Axis::X)).point, DVec3::new(2., 1.7, 0.));
    assert_eq!(
        quantize(Some(DVec3::Y), None).point,
        DVec3::new(2., 1.7, 0.)
    );
    // An axis crossing a face is a fixed intersection, with no grid freedom.
    assert_eq!(quantize(None, Some(Axis::Z)).point, target.point);
    assert!(model.face_contains(&model.faces[&face], quantize(None, None).point, true));

    let mut model = benchup_core::Model::default();
    let a = DVec3::new(0.23, 0.37, 0.41);
    let direction = DVec3::new(4., 2., 0.);
    let edge = model.add_edge(a, a + direction).unwrap();
    let target = Snap {
        point: a + direction * 0.3,
        kind: Inference::OnEdge,
    };
    let snapped = grid::snap_with_geometry(target, 1., Some(DVec3::Z), None, &model, None);
    assert!((snapped.point.x - 1.).abs() < 1e-7);
    assert!((snapped.point - a).cross(direction).length() < 1e-7);
    // A crossing lock must not slide along the edge or detach from it.
    for (plane, axis) in [(None, Some(Axis::X)), (Some(DVec3::Y), None)] {
        assert_eq!(
            grid::snap_with_geometry(target, 1., plane, axis, &model, None).point,
            target.point
        );
    }
    assert_eq!(
        grid::snap_with_geometry(
            target,
            1.,
            None,
            None,
            &model,
            Some(&BTreeSet::from([edge]))
        )
        .point,
        target.point
    );
}

#[test]
fn combined_grid_snaps_preserve_exact_targets_and_geometry_boundaries() {
    let mut model = benchup_core::Model::default();
    let a = DVec3::new(0.1, 0.2, 0.3);
    let b = DVec3::new(0.4, 0.2, 0.3);
    model.add_edge(a, b).unwrap();
    let point = a.lerp(b, 0.4);
    for kind in [
        Inference::Endpoint,
        Inference::Midpoint,
        Inference::FaceCenter,
        Inference::Origin,
        Inference::Aligned,
        Inference::OnEdge,
    ] {
        let target = Snap { point, kind };
        assert_eq!(
            grid::snap_with_geometry(target, 1., None, None, &model, None).point,
            point
        );
    }
    let mut h = Harness::new();
    modeling_rectangle(&mut h);
    let target = Snap {
        point: DVec3::new(3.8, 1.7, 0.),
        kind: Inference::OnFace,
    };
    // Rounding to x=5 would leave the face. Preserve the geometry instead.
    assert_eq!(
        grid::snap_with_geometry(target, 5., None, None, &h.app.doc.model, None).point,
        target.point
    );
}

#[test]
fn drawing_and_measurement_tools_combine_axis_surface_and_grid_snapping() {
    for tool in [Tool::Line, Tool::TapeMeasure, Tool::Protractor, Tool::Text] {
        let mut h = Harness::new();
        modeling_rectangle(&mut h);
        h.app.set_tool(tool);
        let start = DVec3::new(0.23, 1.37, 0.);
        let target = DVec3::new(2.3, 1.37, 0.);
        if tool == Tool::Line {
            h.app.line_start = Some(start);
        } else {
            h.app.measurement = Some(measurement_tools::Measurement {
                points: vec![start],
                ..Default::default()
            });
        }
        h.app.set_axis_lock(Some(Axis::X), &h.ctx);
        hover(&mut h, target);
        assert_eq!(h.app.snap.unwrap().kind, Inference::OnFace, "{tool:?}");
        assert!(h.app.snap.unwrap().point.distance(target) < 1e-5);
        h.app.snap_to_grid = true;
        h.app.doc.display.grid_auto_size = false;
        h.app.doc.display.grid_spacing = 0.5;
        hover(&mut h, target);
        let snap = h.app.snap.unwrap();
        assert_eq!(snap.kind, Inference::OnFace, "{tool:?}");
        assert!(
            snap.point.distance(DVec3::new(2.5, 1.37, 0.)) < 1e-7,
            "{tool:?}: {snap:?}"
        );
        if tool == Tool::Text {
            assert!(
                (h.app.measurement.as_ref().unwrap().offset - (snap.point - start)).length() < 1e-7
            );
        }
        h.click(h.at(target));
        if tool == Tool::Line {
            assert!(h.app.line_start.unwrap().distance(snap.point) < 1e-7);
        } else if tool == Tool::Text {
            assert!(h.app.text_editor.is_some());
        } else {
            assert!(h.app.measurement.as_ref().unwrap().points[1].distance(snap.point) < 1e-7);
        }
    }
}

#[test]
fn locked_axis_projection_quantizes_a_hovered_edge_reference() {
    let mut h = Harness::new();
    h.app
        .doc
        .model
        .add_edge(DVec3::new(0., 4., 0.), DVec3::new(6., 4., 0.))
        .unwrap();
    h.app.set_tool(Tool::Line);
    h.app.line_start = Some(DVec3::new(0.23, 1.37, 0.));
    h.app.set_axis_lock(Some(Axis::X), &h.ctx);
    h.app.snap_to_grid = true;
    h.app.doc.display.grid_auto_size = false;
    h.app.doc.display.grid_spacing = 0.5;
    hover(&mut h, DVec3::new(2.3, 4., 0.));
    let snapped = h.app.snap.unwrap();
    assert_eq!(snapped.kind, Inference::Aligned);
    assert!(snapped.point.distance(DVec3::new(2.5, 1.37, 0.)) < 1e-7);
    h.click(h.at(DVec3::new(2.3, 4., 0.)));
    assert!(h.app.line_start.unwrap().distance(snapped.point) < 1e-7);
}

#[test]
fn move_and_scale_combine_axis_surface_and_grid_snapping() {
    for tool in [Tool::Move, Tool::Scale] {
        let mut h = Harness::new();
        modeling_rectangle(&mut h);
        let start = DVec3::new(0.23, 1.37, 0.);
        let edge = h
            .app
            .doc
            .model
            .add_edge(start, start + DVec3::Y * 0.5)
            .unwrap();
        h.app.set_tool(tool);
        h.app.selected.insert(edge);
        h.app.begin_modeling(h.at(start), &h.ctx);
        h.app.set_axis_lock(Some(Axis::X), &h.ctx);
        h.app.snap_to_grid = true;
        h.app.doc.display.grid_auto_size = false;
        h.app.doc.display.grid_spacing = 0.5;
        h.app.update_modeling(h.at(DVec3::new(2.3, 1.37, 0.)));
        let edit = h.app.modeling.as_ref().unwrap();
        assert_eq!(edit.snap.unwrap().kind, Inference::OnFace, "{tool:?}");
        assert!(edit.snap.unwrap().point.distance(DVec3::new(2.5, 1.37, 0.)) < 1e-7);
        assert!(edit.direction.cross(DVec3::X).length() < 1e-7);
    }
}

#[test]
fn push_pull_combines_axis_references_with_grid_and_commits_the_preview() {
    let mut h = Harness::new();
    modeling_rectangle(&mut h);
    h.app.set_tool(Tool::PushPull);
    h.app.begin_modeling(h.at(DVec3::new(2., 2., 0.)), &h.ctx);
    h.app.doc.snap_to_geometry = false;
    h.app.snap_to_grid = true;
    h.app.doc.display.grid_auto_size = false;
    h.app.doc.display.grid_spacing = 0.5;
    let cursor = h.at(DVec3::new(0., 0., 2.3));
    h.app.update_modeling(cursor);
    let edit = h.app.modeling.as_ref().unwrap();
    assert!(matches!(
        edit.snap.unwrap().kind,
        Inference::OnAxis(Axis::Z)
    ));
    assert!((edit.value.abs() - 2.5).abs() < 1e-7);
    let preview = edit.preview.clone().unwrap();
    h.app.commit_modeling(&h.ctx);
    assert_eq!(h.app.doc.model, preview);
}

#[test]
fn grid_snapping_shapes_stay_on_each_locked_plane() {
    for axis in [Axis::X, Axis::Y, Axis::Z] {
        let mut h = Harness::new();
        h.app.doc.snap_to_geometry = false;
        h.app.doc.snap_to_axes = false;
        h.app.snap_to_grid = true;
        h.app.set_tool(Tool::Rectangle);
        h.click(h.at(DVec3::ZERO));
        h.app.set_axis_lock(Some(axis), &h.ctx);
        let drawing = h.app.drawing.as_ref().unwrap();
        let (origin, u, v) = (drawing.origin, drawing.u, drawing.v);
        hover(&mut h, origin + u * 2.3 + v * 1.7);
        let point = h.app.snap.unwrap().point;
        assert!(point.distance(origin + u * 2. + v * 2.) < 1e-7);
        assert!((point - origin).dot(axis.vector()).abs() < 1e-7);
    }
}

#[test]
fn grid_snapping_move_and_measurement_use_grid_points() {
    let mut h = Harness::new();
    h.app.doc.snap_to_geometry = false;
    h.app.doc.snap_to_axes = false;
    h.app.snap_to_grid = true;
    let edge = h.app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
    h.app.selected.insert(edge);
    h.app.set_tool(Tool::Move);
    h.app.begin_modeling(h.at(DVec3::ZERO), &h.ctx);
    hover(&mut h, DVec3::new(2.3, -1.7, 0.));
    let edit = h.app.modeling.as_ref().unwrap();
    assert!(edit.direction.distance(DVec3::new(2., -2., 0.)) < 1e-7);
    h.key(Key::Escape);
    h.app.set_tool(Tool::TapeMeasure);
    hover(&mut h, DVec3::new(2.3, -1.7, 0.));
    assert!(h.app.snap.unwrap().point.distance(DVec3::new(2., -2., 0.)) < 1e-7);
}

#[test]
fn geometry_snapping_menu_toggles_are_independent_preferences() {
    let mut h = Harness::new();
    assert!(h.app.snap_to_edge);
    assert!(h.app.snap_to_face);
    assert!(h.app.snap_to_face_center);
    let snapping = accessible_control_position(&mut h, tr!("app.snapping"));
    h.click(snapping);
    assert!(!h.app.snap_only_visible);
    for label in ["Snap to edge", "Snap to face", "Snap to face center", "Snap to guide", "Only to visible element"] {
        let output = h.frame(vec![], egui::Modifiers::NONE);
        let checkbox = text_position(&output, label);
        h.click(checkbox);
        assert_eq!(h.app.snap_only_visible, label == "Only to visible element");
        assert_eq!(h.app.snap_to_edge, label != "Snap to edge");
        assert_eq!(h.app.snap_to_face, label != "Snap to face");
        assert_eq!(h.app.snap_to_face_center, label != "Snap to face center");
        assert_eq!(h.app.snap_to_guide, label != "Snap to guide");
        assert!(h.app.doc.snap_to_geometry);
        assert!(h.app.doc.snap_to_axes);
        assert!(!h.app.project.modified);
        h.click(checkbox);
        assert!(h.app.snap_to_edge);
        assert!(h.app.snap_to_face);
        assert!(h.app.snap_to_face_center);
        assert!(h.app.snap_to_guide);
        assert!(!h.app.snap_only_visible);
    }
}

#[test]
fn drawing_uses_edge_and_face_preferences_with_cached_picking() {
    let mut h = Harness::new();
    h.app.set_tool(Tool::Line);
    h.app.doc.snap_to_axes = false;
    h.app
        .doc
        .model
        .add_edge(DVec3::new(0., 0., 2.), DVec3::new(6., 0., 2.))
        .unwrap();
    let edge_target = DVec3::new(1.5, 0., 2.);
    hover(&mut h, edge_target);
    assert_eq!(h.app.snap.unwrap().kind, Inference::OnEdge);
    h.app.snap_to_edge = false;
    for point in [edge_target, DVec3::new(0., 0., 2.), DVec3::new(3., 0., 2.)] {
        hover(&mut h, point);
        assert_eq!(h.app.snap.unwrap().kind, Inference::Plane);
    }
    for (a, b) in [
        (DVec3::new(-3., -3., 4.), DVec3::new(3., -3., 4.)),
        (DVec3::new(3., -3., 4.), DVec3::new(3., 3., 4.)),
        (DVec3::new(3., 3., 4.), DVec3::new(-3., 3., 4.)),
        (DVec3::new(-3., 3., 4.), DVec3::new(-3., -3., 4.)),
    ] {
        h.app.doc.model.add_edge(a, b).unwrap();
    }
    let face_target = DVec3::new(0.5, 0.5, 4.);
    hover(&mut h, face_target);
    assert_eq!(h.app.snap.unwrap().kind, Inference::OnFace);
    h.app.snap_to_face = false;
    hover(&mut h, face_target);
    assert_eq!(h.app.snap.unwrap().kind, Inference::Plane);
    hover(&mut h, DVec3::new(0., 0., 4.));
    assert_eq!(h.app.snap.unwrap().kind, Inference::FaceCenter);
    h.app.snap_to_face_center = false;
    hover(&mut h, DVec3::new(0., 0., 4.));
    assert_eq!(h.app.snap.unwrap().kind, Inference::Plane);
}
