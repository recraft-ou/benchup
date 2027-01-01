use super::*;
#[cfg(test)]
use crate::test_ui::ContextExt as _;
use eframe::Storage;

#[derive(Default)]
struct MemoryStorage {
    values: BTreeMap<String, String>,
    flushes: usize,
}
impl Storage for MemoryStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.values.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        self.values.insert(key.to_owned(), value);
    }
    fn remove_string(&mut self, key: &str) {
        self.values.remove(key);
    }
    fn flush(&mut self) {
        self.flushes += 1;
    }
}

struct UiHarness {
    app: BenchUpApp,
    ctx: egui::Context,
    time: f64,
    size: Vec2,
}
impl UiHarness {
    fn new() -> Self {
        let ctx = egui::Context::default();
        apply(&ctx);
        let mut harness = Self {
            app: BenchUpApp::with_document(Document::default(), None, true),
            ctx,
            time: 0.,
            size: egui::vec2(1000., 700.),
        };
        harness.frame(vec![]);
        harness.frame(vec![]);
        harness
    }
    fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
        self.time += 0.01;
        self.ctx.run_test_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                time: Some(self.time),
                events,
                ..Default::default()
            },
            |ui| {
                if self.app.project.start_open {
                    self.app.project_start(ui);
                } else {
                    self.app.viewport_panel(ui);
                }
            },
        )
    }
    fn pointer(&mut self, pos: Pos2, button: egui::PointerButton, pressed: bool) {
        self.frame(vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
    }
    fn click(&mut self, pos: Pos2) {
        self.pointer(pos, egui::PointerButton::Primary, true);
        self.pointer(pos, egui::PointerButton::Primary, false);
    }
    fn label_in(&mut self, label: &str, rect: Rect) -> Pos2 {
        self.frame(vec![])
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == label => {
                    let pos = text.pos + text.galley.rect.center().to_vec2();
                    rect.contains(pos).then_some(pos)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {label}"))
    }

    fn stock_more_icon(&mut self, panel: Rect) -> Pos2 {
        let output = self.frame(vec![]);
        let mut dots = Vec::new();
        for shape in &output.shapes {
            match &shape.shape {
                egui::Shape::Circle(dot)
                    if panel.contains(dot.center) && dot.center.x > panel.right() - 40. =>
                {
                    dots.push(dot.center)
                }
                egui::Shape::Text(text) if panel.contains(text.pos) => {
                    assert_ne!(text.galley.job.text, tr!("sketch.more"));
                }
                _ => {}
            }
        }
        assert_eq!(dots.len(), 3);
        let center = dots[1];
        assert!(
            output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Rect(button)
                if button.rect.contains(center) && button.rect.center().distance(center) < 1.)
            }),
            "ellipsis must be centered in its button"
        );
        if let Some(stock) = self.app.sketch_stock() {
            assert!(output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Rect(swatch)
                    if panel.contains_rect(swatch.rect) && swatch.fill == stock.color()
                        && swatch.rect.width() <= 34. && swatch.rect.right() < center.x
                        && (swatch.rect.center().y - center.y).abs() < 1.)
            }));
        }
        center
    }
}

#[test]
fn parts_grouping_is_outside_viewport_camera_controls() {
    let mut harness = UiHarness::new();
    let viewport = harness.app.viewport;
    let output = harness.frame(vec![]);
    for label in [tr!("design.shape"), tr!("sidebar.materials")] {
        assert!(!output.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Text(text)
                if text.galley.job.text == label && viewport.contains(text.pos))
        }));
    }
    for label in ["3D", "Front", "Side", "Top"] {
        harness.label_in(label, viewport);
    }
}

#[test]
fn joinery_rail_only_shows_select_and_orbit_and_remembers_clicks() {
    check_navigation_rail(MainSection::Joinery);
}

#[test]
fn shaping_rail_places_profiles_and_tools_after_navigation_and_remembers_clicks() {
    check_navigation_rail(MainSection::Shaping);
}

#[test]
fn shaping_saved_profiles_only_appear_in_the_profiles_flyout_and_arm_their_full_settings() {
    use benchup_core::router::{Node, Pattern, Settings};
    let mut h = UiHarness::new();
    h.app.main_section = MainSection::Shaping;
    h.frame(vec![]);
    let native = h.app.tool_rail_rect(h.app.viewport).unwrap();
    let mut settings = Settings::matched_bit(Pattern::Drawn(vec![
        Node::new(0.007, 0.), Node::new(0., 0.004), Node::new(0., 0.01905),
    ]));
    std::sync::Arc::make_mut(settings.bit.as_mut().unwrap()).name = "My bevel".into();
    settings.reverse = true;
    h.app.router.library.saved.push(settings.clone());
    h.frame(vec![]);
    let rail = h.app.tool_rail_rect(h.app.viewport).unwrap();
    assert_eq!(rail, native);
    let profiles = h.label_in(tr!("sidebar.profiles"), rail);
    h.frame(vec![egui::Event::PointerMoved(profiles)]);
    h.frame(vec![]);
    let saved = h.label_in("My bevel", Rect::from_min_max(Pos2::ZERO, rail.right_top()+egui::vec2(200.,0.)));
    assert!(saved.y < rail.top());
    h.click(saved);
    assert_eq!(h.app.router.settings, settings);
    assert_eq!(h.app.shaping_brush_profile(), Some(settings.profile));
    assert!(!h.app.project.modified);
}

fn check_navigation_rail(section: MainSection) {
    let mut harness = UiHarness::new();
    harness.app.drop_rail_tool(
        tool_rail::RailDrag::Slot(Tool::Orbit),
        tool_rail::RailDrop::Group(Tool::Move, 1),
    );
    harness.size.x = 1500.;
    harness.frame(vec![]);
    let design_groups = harness.app.rail_groups.clone();
    let design_rail = harness.app.tool_rail_rect(harness.app.viewport).unwrap();
    harness.app.main_section = section;
    harness.frame(vec![]);
    let rail = harness.app.tool_rail_rect(harness.app.viewport).unwrap();
    let output = harness.frame(vec![]);
    let labels: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if rail.contains(text.pos) => Some(text.galley.job.text.as_str()),
            _ => None,
        })
        .collect();
    let mut choices = vec![(Tool::Select, None), (Tool::Orbit, None)];
    if section == MainSection::Shaping {
        choices.push((Tool::Clean, None));
        choices.push((Tool::Router, Some(router::SHAPING_PROFILES[0])));
    } else {
        assert!(rail.width() < design_rail.width());
    }
    let mut expected: Vec<_> = choices.iter().map(|(tool, profile)|
        profile.map_or_else(|| tool.label(), |_| tr!("sidebar.profiles"))).collect();
    if section == MainSection::Shaping {
        choices.push((Tool::Router, None));
        expected.push(tr!("drill.tool"));
    }
    assert_eq!(labels, expected);
    assert_eq!(rail.center(), design_rail.center());
    let mut storage = MemoryStorage::default();
    // Change the initial selection so even the first click must be saved.
    harness.app.set_tool(Tool::Orbit);
    for ((tool, profile), label) in choices.into_iter().zip(expected) {
        let button = harness.label_in(label, rail);
        harness.click(button);
        if harness.app.drilling() {
            harness.app.router.diameter = 0.015;
            harness.app.router.through = false;
            harness.app.router.drill_depth = 0.024;
            let grid = &mut harness.app.router.grid;
            grid.dynamic = true;
            grid.axis = drill_grid::Axis::Z;
            grid.angle = 35.;
            grid.columns = drill_grid::Line {
                count: 4, pitch: 0.019, align: drill_grid::Align::Start, inset: 0.01,
            };
            grid.rows = drill_grid::Line {
                count: 3, pitch: 0.05, align: drill_grid::Align::End, inset: 0.03,
            };
        }
        assert_eq!(harness.app.tool, tool);
        assert_eq!(harness.app.shaping_brush_profile(), profile);
        assert_eq!(harness.app.rail_groups, design_groups);
        assert!(!harness.app.project.modified);
        harness.app.persist_inspector_changes(&harness.ctx, Some(&mut storage), false);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.main_section, section);
        assert_eq!(restored.tool, tool);
        assert_eq!(restored.shaping_brush_profile(), profile);
        assert_eq!(restored.drilling(), label == tr!("drill.tool"));
        assert_eq!(restored.router, harness.app.router);
        assert_eq!(restored.router.shaping_clean, tool == Tool::Clean);
        if tool == Tool::Clean {
            let ctx = egui::Context::default();
            restored.switch_main_section(MainSection::Design, &ctx);
            assert_eq!(restored.tool, Tool::Select);
            restored.persist_inspector_changes(&ctx, Some(&mut storage), false);
            let mut reopened = BenchUpApp::with_document(Document::default(), None, true);
            reopened.restore_inspector_preferences(&ctx, Some(&storage));
            assert_eq!(reopened.main_section, MainSection::Design);
            assert_eq!(reopened.tool, Tool::Select);
            reopened.switch_main_section(MainSection::Shaping, &ctx);
            assert_eq!(reopened.tool, Tool::Clean);
            assert!(reopened.doc.history.is_empty());
        }
        if matches!(tool, Tool::Select | Tool::Orbit) {
            assert_eq!(restored.joinery.orbit, section == MainSection::Joinery && tool == Tool::Orbit);
            assert_eq!(restored.router.shaping_orbit, section == MainSection::Shaping && tool == Tool::Orbit);
        }
        assert_eq!(restored.rail_groups, design_groups);
    }
    harness.app.main_section = MainSection::Design;
    assert_eq!(harness.app.tool_rail_rect(harness.app.viewport), Some(design_rail));
}

#[test]
fn joinery_view_controls_share_the_right_toolbar_with_tool_options() {
    for (width, tool, fits_beside_camera) in [
        (1000., Tool::Orbit, true),
        (560., Tool::Orbit, false),
        (320., Tool::Select, false),
    ] {
        let mut h = UiHarness::new();
        h.size.x = width;
        h.app.switch_main_section(MainSection::Joinery, &h.ctx);
        h.app.set_tool(tool);
        h.frame(vec![]);
        let viewport = h.app.viewport;
        let top = h.label_in("Top", viewport);
        let [inside, solid, explode] =
            ["See inside", "Solid", "Explode"].map(|label| h.label_in(label, viewport));
        assert!(inside.x < solid.x && solid.x < explode.x);
        assert!((inside.y - explode.y).abs() < 2.);
        assert!(viewport.right() - explode.x < 55.);
        if fits_beside_camera {
            assert!(top.x < inside.x && (top.y - inside.y).abs() < 2.);
        } else {
            assert!(top.y < inside.y);
        }
        if tool == Tool::Orbit {
            let focus = h.label_in(tr!("orbit.set_focus"), viewport);
            let origin = h.label_in(h.app.orbit_origin.label(), viewport);
            assert!(focus.x < origin.x && origin.x < inside.x);
            assert!((focus.y - inside.y).abs() < 2.);
            assert!((origin.y - inside.y).abs() < 2.);
        }
        h.click(inside);
        assert!(h.app.doc.display.x_ray);
        h.click(solid);
        assert!(!h.app.doc.display.x_ray);
    }
}

#[test]
fn materials_appearance_keeps_the_design_tool_active() {
    let mut harness = UiHarness::new();
    harness.app.set_tool(Tool::Move);
    for style in [benchup_core::FaceStyle::Materials, benchup_core::FaceStyle::Shaded] {
        harness.app.doc.display.face_style = style;
        harness.frame(vec![]);
        assert_eq!(harness.app.tool, Tool::Move);
        assert!(harness.app.active_material_tool().is_none());
    }
}

#[test]
fn stock_picker_is_separate_from_axis_locks_and_selects_without_drawing() {
    use stock_settings::Stock;

    for width in [1100., 520., 260.] {
        let mut h = UiHarness::new();
        h.ctx
            .style_mut_of(h.ctx.theme(), |style| style.animation_time = 0.);
        h.size.x = width;
        h.app.general_settings.stock.wood = ["White oak", "Black walnut", "Birch", "Pine", "Maple"]
            .map(|name| Stock {
                name: name.into(),
                ..Default::default()
            })
            .to_vec();
        h.app.set_tool(Tool::Sketch);
        h.frame(vec![]);
        h.frame(vec![]);
        let panel = |layer: egui::LayerId| egui::AreaState::load(&h.ctx, layer.id).unwrap().rect();
        let stock = panel(sketch_tool::stock_layer_id());
        let axes = panel(axis_lock_layer_id());
        let viewport = h.app.viewport;
        assert!(viewport.contains_rect(stock) && !stock.intersects(axes));
        assert!((stock.width() - (viewport.width() - 24.).min(282.)).abs() < 1.);
        assert!(stock.bottom() < h.app.tool_rail_rect(viewport).unwrap().top());
        if width > 600. {
            assert!(stock.right() < axes.left());
            assert!((stock.bottom() - axes.bottom()).abs() < 1.);
        } else {
            assert!(stock.bottom() < axes.top());
            assert!((stock.center().x - axes.center().x).abs() < 1.);
        }
        h.label_in(tr!("viewports.axis_lock"), axes);
        h.label_in(tr!("stock_settings.wood_stock"), stock);
        let mut last_x = stock.left();
        for name in ["White oak", "Black walnut", "Birch", "Pine", "Maple"] {
            let label = h.label_in(name, stock);
            assert!(label.x > last_x);
            last_x = label.x;
        }
        let more = h.stock_more_icon(stock);
        h.click(more);
        assert!(!egui::Popup::is_any_open(&h.ctx));
        let walnut = h.label_in("Black walnut", stock);
        h.click(walnut - egui::vec2(0., 18.));
        assert_eq!(h.app.sketch_stock().unwrap().name, "Black walnut");
        assert!(!egui::Popup::is_any_open(&h.ctx));
        assert!(h.app.drawing.is_none() && !h.app.project.modified);

        h.app.general_settings.stock.wood.push(Stock {
            name: "Elm".into(),
            ..Default::default()
        });
        h.frame(vec![]);
        h.click(more);
        h.frame(vec![]);
        let elm = h.label_in("Elm", viewport);
        h.click(elm);
        assert_eq!(h.app.sketch_stock().unwrap().name, "Elm");
        h.label_in("Elm", stock);
        assert!(h.app.drawing.is_none() && !h.app.project.modified);
    }
}

#[test]
fn stock_picker_more_keeps_every_entry_reachable_and_restores_the_choice() {
    let mut h = UiHarness::new();
    h.ctx
        .style_mut_of(h.ctx.theme(), |style| style.animation_time = 0.);
    h.app.general_settings.stock.wood =
        ["Oak", "Ash", "Birch", "Pine", "Maple", "Elm", "Teak", "Fir"]
            .map(|name| stock_settings::Stock {
                name: name.into(),
                ..Default::default()
            })
            .to_vec();
    let catalog = h.app.general_settings.stock.wood.clone();
    h.app.set_tool(Tool::Sketch);
    h.frame(vec![]);
    h.frame(vec![]);
    let viewport = h.app.viewport;
    let stock = egui::AreaState::load(&h.ctx, sketch_tool::stock_layer_id().id)
        .unwrap()
        .rect();
    let mut storage = MemoryStorage::default();
    h.app
        .persist_inspector_changes(&h.ctx, Some(&mut storage), false);
    let more = h.stock_more_icon(stock);
    h.click(more);
    h.frame(vec![]);
    let teak = h.label_in("Teak", viewport);
    assert!(!stock.contains(teak));
    let menu = h.frame(vec![]);
    let dimensions = "0.019 × 0.089 × 2.440 m";
    let mut left_edges = menu.shapes.iter().filter_map(|shape| match &shape.shape {
        egui::Shape::Text(text)
            if text.pos.y < stock.top()
                && (text.galley.job.text == dimensions
                    || matches!(text.galley.job.text.as_str(), "Elm" | "Teak" | "Fir")) =>
        {
            Some(text.pos.x + text.galley.rect.left())
        }
        _ => None,
    });
    let first = left_edges.next().unwrap();
    assert_eq!(left_edges.clone().count(), 5);
    assert!(left_edges.all(|x| (x - first).abs() < 1.));
    h.click(teak);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    assert_eq!(h.app.sketch_stock().unwrap().id, catalog[6].id);
    h.label_in("Teak", stock);
    assert!(h.app.drawing.is_none() && !h.app.project.modified);
    h.app
        .persist_inspector_changes(&h.ctx, Some(&mut storage), false);
    let mut restored = BenchUpApp::with_document(Document::default(), None, true);
    restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
    assert_eq!(restored.sketch_stock().unwrap().id, catalog[6].id);
    assert_eq!(restored.general_settings.stock.wood, catalog);
    h.click(more);
    h.frame(vec![]);
    let maple = h.label_in("Maple", viewport);
    assert!(!stock.contains(maple));
    h.label_in("Elm", viewport);
    h.label_in("Fir", viewport);
    h.click(maple);
    assert_eq!(h.app.sketch_stock().unwrap().id, catalog[4].id);
    assert!(h.app.drawing.is_none() && !h.app.project.modified);
}

#[test]
fn stock_picker_dimension_locks_are_independent_of_more() {
    let mut h = UiHarness::new();
    h.ctx
        .style_mut_of(h.ctx.theme(), |style| style.animation_time = 0.);
    h.app.set_tool(Tool::Sketch);
    h.frame(vec![]);
    h.frame(vec![]);
    let stock = egui::AreaState::load(&h.ctx, sketch_tool::stock_layer_id().id)
        .unwrap()
        .rect();
    let viewport = h.app.viewport;
    let more = h.stock_more_icon(stock);
    h.click(more);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    h.app
        .general_settings
        .stock
        .wood
        .push(stock_settings::Stock::default());
    h.stock_more_icon(stock);
    h.label_in("0.019 × 0.089 × 2.440 m", stock);
    h.app.doc.display.units.length = benchup_core::LengthUnit::Inches;
    h.app.doc.display.units.length_format = benchup_core::LengthFormat::Fractional;
    let size = h.label_in("3/4 × 3 1/2 × 96 1/16 in", stock);
    h.click(size);
    h.frame(vec![]);
    for key in [
        tr!("stock_settings.thickness"),
        tr!("stock_settings.width"),
        tr!("stock_settings.length"),
    ] {
        h.label_in(key, viewport);
    }
    assert!(egui::Popup::is_any_open(&h.ctx));
    assert!(h.app.drawing.is_none() && !h.app.project.modified);
}

#[test]
fn axis_lock_panel_is_centered_and_clickable_before_choosing_a_base_point() {
    for width in [1920., 520., 260.] {
        let mut harness = UiHarness::new();
        harness
            .ctx
            .style_mut_of(harness.ctx.theme(), |style| style.animation_time = 0.);
        harness.size.x = width;
        harness.app.set_tool(Tool::Move);
        harness.frame(vec![]);
        let viewport = harness.app.viewport;
        let [x, y, z, clear] = [
            tr!("shortcuts.arrow_right"),
            tr!("shortcuts.arrow_left"),
            tr!("shortcuts.arrow_up"),
            tr!("shortcuts.arrow_down"),
        ]
        .map(|shortcut| harness.label_in(shortcut, viewport));
        let rail = harness.app.tool_rail_rect(viewport).unwrap();
        let bar = egui::AreaState::load(&harness.ctx, viewports::axis_lock_layer_id().id)
            .unwrap()
            .rect();
        assert!(x.x < y.x);
        assert!((bar.center().x - rail.center().x).abs() < 1.);
        assert!(bar.bottom() < rail.top());
        assert!(viewport.contains_rect(bar));
        assert!([x, y, z, clear].iter().all(|point| bar.contains(*point)));
        let compass = Rect::from_center_size(
            harness.app.compass_center().unwrap(),
            Vec2::splat(2. * COMPASS_RADIUS),
        );
        assert!(!compass.intersects(bar));
        harness.label_in(tr!("viewports.axis_unlocked"), bar);

        harness.click(x);
        assert_eq!(harness.app.single_axis_lock(), Some(Axis::X));
        harness.label_in(
            &tr!("viewports.axis_locked", axis = tr!("settings.x_axis")),
            bar,
        );
        harness.click(y);
        assert_eq!(harness.app.plane_lock(), Some(Axis::Z));
        harness.label_in(&tr!("viewports.plane_locked", plane = "XY"), bar);
        harness.click(z);
        assert_eq!(harness.app.plane_lock(), Some(Axis::Z));
        harness.click(clear);
        assert_eq!(harness.app.axis_constraint(), None);
        harness.label_in(tr!("viewports.axis_unlocked"), bar);
        assert!(harness.app.modeling.is_none());
        assert!(!harness.app.project.modified);
    }
}

#[test]
fn axis_lock_panel_slides_up_and_down_with_tool_availability() {
    let mut harness = UiHarness::new();
    let layer = viewports::axis_lock_layer_id();
    harness
        .ctx
        .style_mut_of(harness.ctx.theme(), |style| style.animation_time = 0.2);
    assert!(egui::AreaState::load(&harness.ctx, layer.id).is_none());
    harness.app.set_tool(Tool::Rectangle);
    for _ in 0..6 {
        harness.frame(vec![]);
    }
    let partially_open = egui::AreaState::load(&harness.ctx, layer.id)
        .unwrap()
        .rect();
    for _ in 0..24 {
        harness.frame(vec![]);
    }
    let open = egui::AreaState::load(&harness.ctx, layer.id)
        .unwrap()
        .rect();
    assert!(partially_open.top() > open.top() + 10.);
    assert!((partially_open.bottom() - open.bottom()).abs() < 1.);
    harness.label_in(tr!("viewports.axis_lock"), open);

    harness.app.set_tool(Tool::Select);
    for _ in 0..6 {
        harness.frame(vec![]);
    }
    let closing = egui::AreaState::load(&harness.ctx, layer.id)
        .unwrap()
        .rect();
    assert!(closing.top() > open.top() + 5.);
    assert_ne!(harness.ctx.layer_id_at(closing.center()), Some(layer));
    for _ in 0..24 {
        harness.frame(vec![]);
    }
    let output = harness.frame(vec![]);
    assert!(!output.shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Text(text)
            if text.galley.job.text == tr!("viewports.axis_lock"))
    }));
}

#[test]
fn shaping_options_slide_above_the_rail_and_save_per_profile_without_model_edits() {
    use benchup_core::router::{Profile, Settings};

    let mut h = UiHarness::new();
    h.app.main_section = MainSection::Shaping;
    h.ctx.style_mut_of(h.ctx.theme(), |style| style.animation_time = 0.2);
    let layer = router::shaping_options_layer_id();
    let bar = |ctx: &egui::Context| egui::AreaState::load(ctx, layer.id).unwrap().rect();
    h.frame(vec![]);
    assert!(egui::AreaState::load(&h.ctx, layer.id).is_none());
    h.app.arm_shaping_brush(Profile::Bevel);
    for _ in 0..6 {
        h.frame(vec![]);
    }
    let opening = bar(&h.ctx);
    for _ in 0..24 {
        h.frame(vec![]);
    }
    let open = bar(&h.ctx);
    let rail = h.app.tool_rail_rect(h.app.viewport).unwrap();
    assert!(opening.top() > open.top() + 10.);
    assert!((opening.bottom() - open.bottom()).abs() < 1.);
    assert!((open.center().x - rail.center().x).abs() < 1.);
    assert!(open.bottom() < rail.top());

    let angle = h.label_in(tr!("router.angle"), open);
    h.click(angle + egui::vec2(0., 17.));
    h.frame(vec![]);
    h.frame(vec![egui::Event::Text("45".into())]);
    let reverse = h.label_in(tr!("router.reverse"), open);
    h.click(reverse);
    let bevel = h.app.router.settings.clone();
    assert_eq!(bevel.angle_degrees, 45.);
    assert!(bevel.reverse);
    assert!(h.app.doc.history.is_empty());
    assert!(!h.app.project.modified);

    h.app.set_tool(Tool::Select);
    for _ in 0..6 {
        h.frame(vec![]);
    }
    let closing = bar(&h.ctx);
    assert!(closing.top() > open.top() + 5.);
    assert_ne!(h.ctx.layer_id_at(closing.center()), Some(layer));

    h.app.arm_shaping_brush(Profile::Groove);
    assert_eq!(h.app.router.settings, Settings { profile: Profile::Groove, ..Settings::default() });
    let mut storage = MemoryStorage::default();
    h.app.persist_inspector_changes(&h.ctx, Some(&mut storage), false);
    let mut restored = BenchUpApp::with_document(Document::default(), None, true);
    restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
    restored.arm_shaping_brush(Profile::Bevel);
    assert_eq!(restored.router.settings, bevel);

    h.size.x = 260.;
    for _ in 0..24 {
        h.frame(vec![]);
    }
    let narrow = bar(&h.ctx);
    assert!(h.app.viewport.contains_rect(narrow));
    let width = h.label_in(tr!("router.width"), narrow);
    let depth = h.label_in(tr!("router.depth"), narrow);
    let offset = h.label_in(tr!("router.offset"), narrow);
    let reverse = h.label_in(tr!("router.reverse"), narrow);
    assert!(width.y < offset.y && depth.y < reverse.y);
}

#[test]
fn live_snap_marker_hides_over_viewport_buttons_and_returns_to_the_canvas() {
    let mut harness = UiHarness::new();
    harness.app.set_tool(Tool::Rectangle);
    harness.app.doc.snap_to_axes = false;
    harness.app.doc.snap_to_geometry = false;
    let viewport = harness.app.viewport;
    let buttons = [
        tr!("viewports.three_d"),
        tr!("viewports.side"),
        benchup_core::StandardView::Front.label(),
    ]
    .map(|label| harness.label_in(label, viewport));
    let center = viewport.center();
    let point = center + egui::vec2(75., 55.);
    harness.click(center);
    assert!(harness.app.drawing.is_some());

    let has_label = |output: &egui::FullOutput| {
        output.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Text(text)
                if text.galley.job.text == Inference::Plane.label())
        })
    };
    let has_circle = |output: &egui::FullOutput| {
        output.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Circle(circle)
                if circle.radius == 4. && circle.center.distance(point) < 1.)
        })
    };
    for button in buttons {
        let canvas = harness.frame(vec![egui::Event::PointerMoved(point)]);
        assert!(has_label(&canvas));
        assert!(has_circle(&canvas));
        let snap = harness.app.snap.unwrap();
        assert_eq!(snap.kind, Inference::Plane);

        let over_button = harness.frame(vec![egui::Event::PointerMoved(button)]);
        assert!(!has_label(&over_button));
        assert!(!has_circle(&over_button));
        assert_eq!(harness.app.snap.unwrap().point, snap.point);
        assert!(harness.app.drawing.is_some());
    }
    let canvas = harness.frame(vec![egui::Event::PointerMoved(point)]);
    assert!(has_label(&canvas));
    assert!(has_circle(&canvas));
}

#[test]
fn new_project_notice_tracks_the_viewport_center_until_it_expires() {
    let mut harness = UiHarness::new();
    harness.app.request_project(projects::Action::New, &harness.ctx);
    assert!(harness.app.project.start_open);
    let screen = Rect::from_min_size(Pos2::ZERO, harness.size);
    let blank = harness.label_in(tr!("start.blank"), screen);
    harness.click(blank);
    assert!(!harness.app.project.start_open);
    let deadline = harness.time + 5.;
    let label = tr!("app.new_project_ready");
    for width in [1000., 320.] {
        harness.size.x = width;
        harness.frame(vec![]);
        let viewport = harness.app.viewport;
        let center = harness.label_in(label, viewport);
        assert!(center.distance(viewport.center()) < 1.);
    }

    // Exercise the same canvas renderer in an offset pane of a larger window.
    let pane = Rect::from_min_max(egui::pos2(430., 120.), egui::pos2(840., 540.));
    let render_pane = |harness: &mut UiHarness, time| {
        harness.ctx.run_test_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 700.))),
                time: Some(time),
                ..Default::default()
            },
            |ui| {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(pane));
                harness.app.viewport_workspace(&mut child);
            },
        )
    };
    let notice_center = |output: egui::FullOutput| {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.job.text == label => {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        })
    };
    assert!(notice_center(render_pane(&mut harness, deadline - 0.01))
        .unwrap()
        .distance(pane.center()) < 1.);
    assert!(notice_center(render_pane(&mut harness, deadline)).is_none());
}

#[test]
fn quick_view_and_surface_controls_work_during_an_orbit_drag() {
    use egui::accesskit::{Action, ActionRequest, TreeId};

    let mut harness = UiHarness::new();
    harness.ctx.enable_accesskit();
    harness.app.set_tool(Tool::Orbit);
    harness.frame(vec![]);
    harness.time += 1.;
    let viewport = harness.app.viewport;
    let start = viewport.center();
    let yaw = harness.app.doc.camera.yaw;
    harness.pointer(start, egui::PointerButton::Middle, true);
    let output = harness.frame(vec![egui::Event::PointerMoved(
        start + egui::vec2(40., 12.),
    )]);
    assert!(harness.app.navigating());
    assert_ne!(harness.app.doc.camera.yaw, yaw);

    let nodes = output.platform_output.accesskit_update.unwrap().nodes;
    let control = |label| {
        let (id, node) = nodes
            .iter()
            .find(|(_, node)| node.label() == Some(label))
            .unwrap_or_else(|| panic!("missing {label}"));
        assert!(!node.is_disabled(), "{label}");
        *id
    };
    control(tr!("orbit.set_focus"));
    let top = control("Top");
    let x_ray = control("X-Ray");
    let activate = |target_node| {
        egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node,
            data: None,
        })
    };
    harness.frame(vec![activate(top), activate(x_ray)]);
    assert_eq!(harness.app.doc.camera.standard_view(), Some(benchup_core::StandardView::Top));
    assert!(harness.app.doc.display.x_ray);
    assert!(harness.app.view_transition.is_none());
    harness.pointer(start + egui::vec2(40., 12.), egui::PointerButton::Middle, false);
    assert!(harness.app.gesture.is_none());
}

#[test]
fn quick_view_buttons_switch_projection_and_restore_through_preferences() {
    use benchup_core::{Projection, StandardView};

    let mut harness = UiHarness::new();
    let camera = harness.app.doc.camera.clone();
    let revision = harness.app.document_model.revision();
    let rect = harness.app.viewport;
    for (label, view) in [
        ("Front", StandardView::Front),
        ("Side", StandardView::Right),
        ("Top", StandardView::Top),
    ] {
        let button = harness.label_in(label, rect);
        harness.click(button);
        assert_eq!(harness.app.doc.camera.standard_view(), Some(view));
        assert_eq!(harness.app.doc.camera.projection, Projection::Parallel);
        assert_eq!(harness.app.doc.camera.target, camera.target);
        assert_eq!(harness.app.doc.camera.distance, camera.distance);
        assert!(harness.app.gesture.is_none());
        assert_eq!(harness.app.document_model.revision(), revision);
    }

    assert!(harness.app.view_transition.is_some());
    let mut storage = MemoryStorage::default();
    harness
        .app
        .persist_inspector_changes(&harness.ctx, Some(&mut storage), false);
    let mut restored = BenchUpApp::with_document(Document::default(), None, true);
    restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
    assert_eq!(restored.doc.camera, harness.app.doc.camera);
    assert!(restored.view_transition.is_none());

    let button = harness.label_in("3D", rect);
    harness.click(button);
    assert_eq!(harness.app.doc.camera, camera);
}

#[test]
fn section_orbit_controls_follow_the_tool_and_selection() {
    for section in [MainSection::Joinery, MainSection::Shaping] {
        let mut h = UiHarness::new();
        h.app.switch_main_section(section, &h.ctx);
        let edge = h.app.doc.model.add_edge(DVec3::X, DVec3::Y).unwrap();
        for (tool, selected) in [(Tool::Select, false), (Tool::Orbit, false), (Tool::Orbit, true)] {
            h.app.set_tool(tool);
            if selected {
                h.app.selected.insert(edge);
                h.app.setting_orbit_focus = true;
            }
            h.frame(vec![]);
            let output = h.frame(vec![]);
            let visible = tool == Tool::Orbit && (!selected || section == MainSection::Shaping);
            for label in [tr!("orbit.set_focus"), h.app.orbit_origin.label()] {
                assert_eq!(output.shapes.iter().any(|shape| {
                    matches!(&shape.shape, egui::Shape::Text(t) if t.galley.job.text == label)
                }), visible, "{section:?}, {tool:?}, {selected}, {label}");
            }
            if selected {
                assert_eq!(h.app.setting_orbit_focus, visible);
            }
        }
    }
}

#[test]
fn section_orbit_controls_choose_a_pivot_and_place_independent_focus_points() {
    use sidebar::OrbitOrigin;
    let mut h = UiHarness::new();
    let edge = h.app.doc.model.add_edge(DVec3::X, DVec3::Y).unwrap();
    h.app.doc.model.add_edge(-DVec3::X, -DVec3::Y).unwrap();
    let viewport = h.app.viewport;
    for (section, point) in [(MainSection::Joinery, DVec3::X), (MainSection::Shaping, DVec3::Y)] {
        h.app.switch_main_section(section, &h.ctx);
        h.app.set_tool(Tool::Orbit);
        if section == MainSection::Shaping {
            h.app.selected.insert(edge);
        }
        h.frame(vec![]);
        let pivot = h.label_in(h.app.orbit_origin.label(), viewport);
        h.click(pivot);
        h.frame(vec![]);
        for origin in OrbitOrigin::ALL {
            h.label_in(origin.label(), viewport);
        }
        let selection = h.label_in(OrbitOrigin::Selection.label(), viewport);
        h.click(selection);
        assert_eq!(h.app.orbit_origin, OrbitOrigin::Selection);
        let center = if section == MainSection::Shaping { (DVec3::X + DVec3::Y) * 0.5 } else { DVec3::ZERO };
        assert_eq!(h.app.orbit_center(), center);
        h.frame(vec![]);
        let focus = h.label_in(tr!("orbit.set_focus"), viewport);
        h.click(focus);
        assert!(h.app.setting_orbit_focus);
        h.click(viewport.min + pv(h.app.doc.camera.project(point, dv(viewport.size())).unwrap()));
        assert!(!h.app.setting_orbit_focus);
        assert_eq!(h.app.orbit_origin, OrbitOrigin::Focused);
        assert!(h.app.orbit_center().distance(point) < 1e-6);
    }
    h.app.switch_main_section(MainSection::Joinery, &h.ctx);
    assert!(h.app.orbit_center().distance(DVec3::X) < 1e-6);
}

#[test]
fn section_orbit_controls_clear_the_view_buttons_and_profile_when_wrapping() {
    for section in [MainSection::Joinery, MainSection::Shaping] {
        let mut h = UiHarness::new();
        h.app.switch_main_section(section, &h.ctx);
        h.app.set_tool(Tool::Orbit);
        if section == MainSection::Shaping {
            let edge = h.app.doc.model.add_edge(DVec3::X, DVec3::Y).unwrap();
            h.app.doc.model.routes.insert(edge, Default::default());
            h.app.selected.insert(edge);
        }
        for width in [1000., 520.] {
            h.size.x = width;
            for _ in 0..3 {
                h.frame(vec![]);
            }
            let area = |id: &'static str| h.ctx.memory(|m| m.area_rect(egui::Id::unique(id))).unwrap();
            let views = area("viewport-quick-views");
            let options = area("viewport-design-appearance");
            assert!(!views.intersects(options), "{section:?} {views:?} {options:?}");
            if section == MainSection::Shaping {
                assert!(area("shaping/profile-section").top() > options.bottom());
            }
        }
    }
}

#[test]
fn viewport_options_align_on_the_first_frame_after_switching_tools() {
    for (section, appearance) in [
        (MainSection::Design, tr!("sidebar.x_ray")),
        (MainSection::Joinery, tr!("joinery.explode")),
    ] {
        for width in [1000., 520.] {
            let mut h = UiHarness::new();
            h.size.x = width;
            h.app.switch_main_section(section, &h.ctx);
            h.app.set_tool(Tool::Select);
            h.frame(vec![]);
            h.frame(vec![]);

            let appearance_position = |output: egui::FullOutput| {
                output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) if text.galley.job.text == appearance => {
                            Some(text.pos)
                        }
                        _ => None,
                    })
                    .expect("viewport appearance control")
            };
            for tool in [Tool::Orbit, Tool::Select] {
                h.app.set_tool(tool);
                let first = appearance_position(h.frame(vec![]));
                let settled = appearance_position(h.frame(vec![]));
                assert!(
                    first.distance(settled) <= 1.,
                    "{section:?} at {width} with {tool:?}: {first:?} moved to {settled:?}"
                );
            }
        }
    }
}

#[test]
fn orbit_options_are_inline_before_surface_modes() {
    let mut harness = UiHarness::new();
    harness.app.set_tool(Tool::Orbit);
    harness.frame(vec![]);
    harness.frame(vec![]);
    let viewport = harness.app.viewport;
    let focus = harness.label_in(tr!("orbit.set_focus"), viewport);
    let origin = harness.label_in(harness.app.orbit_origin.label(), viewport);
    let wood = harness.label_in(tr!("design.wood"), viewport);
    assert!(focus.x < origin.x && origin.x < wood.x);
    assert!((focus.y - wood.y).abs() <= 1.);
    assert!((origin.y - wood.y).abs() <= 1.);
    let output = harness.frame(vec![]);
    let outline = |point| {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect)
                    if rect.rect.contains(point)
                        && rect.stroke.width > 0.
                        && [8, 9].iter().any(|&radius| {
                            rect.corner_radius == egui::CornerRadius::same(radius)
                        }) =>
                {
                    Some(rect.rect)
                }
                _ => None,
            })
            .expect("viewport control outline")
    };
    let strip = outline(wood);
    for point in [focus, origin] {
        let control = outline(point);
        assert!((control.top() - strip.top()).abs() <= 1.);
        assert!((control.bottom() - strip.bottom()).abs() <= 1.);
    }
}

#[test]
fn appearance_buttons_save_without_editing_the_project() {
    use benchup_core::FaceStyle;

    let mut harness = UiHarness::new();
    let rect = harness.app.viewport;
    let revision = harness.app.document_model.revision();
    let mut storage = MemoryStorage::default();

    // A saved grain overlay must not add a third mode or change when switching views.
    harness.app.doc.display.grain_direction = true;
    assert!(!harness.frame(vec![]).shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Text(text) if text.galley.job.text == tr!("design.grain"))
    }));
    for (label, x_ray) in [(tr!("sidebar.x_ray"), true), (tr!("design.wood"), false)] {
        let button = harness.label_in(label, rect);
        harness.click(button);
        assert!(harness.app.doc.display.grain_direction);
        assert_eq!(harness.app.doc.display.x_ray, x_ray);
        assert_eq!(harness.app.document_model.revision(), revision);
        assert!(!harness.app.project.modified);

        let before = storage.flushes;
        harness
            .app
            .persist_inspector_changes(&harness.ctx, Some(&mut storage), false);
        assert!(storage.flushes > before);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.doc.display, harness.app.doc.display);
    }

    assert_eq!(harness.app.doc.display.face_style, FaceStyle::Materials);
}

#[test]
fn quick_view_motion_retargets_from_the_visible_camera_and_yields_to_canvas_input() {
    use super::quick_views::VIEW_TRANSITION_DURATION;

    let mut harness = UiHarness::new();
    let rect = harness.app.viewport;
    let front = harness.label_in("Front", rect);
    let top = harness.label_in("Top", rect);
    harness.click(front);
    let destination = harness.app.doc.camera.clone();
    harness.time += 0.07;
    harness.pointer(top, egui::PointerButton::Primary, true);
    let visible = harness
        .app
        .view_transition
        .as_ref()
        .unwrap()
        .sample(&destination, harness.time + 0.01)
        .unwrap();
    assert!(visible.projection_blend.is_some());
    harness.pointer(top, egui::PointerButton::Primary, false);
    let destination = harness.app.doc.camera.clone();
    assert_eq!(
        harness
            .app
            .view_transition
            .as_ref()
            .unwrap()
            .sample(&destination, harness.time),
        Some(visible)
    );

    harness.pointer(rect.center(), egui::PointerButton::Primary, true);
    assert!(harness.app.view_transition.is_none());
    assert!(harness.app.gesture.is_some());
    assert!(harness.app.doc.camera.projection_blend.is_none());
    harness.pointer(rect.center(), egui::PointerButton::Primary, false);

    harness.click(front);
    let destination = harness.app.doc.camera.clone();
    harness.time += VIEW_TRANSITION_DURATION;
    harness.frame(vec![]);
    assert!(harness.app.view_transition.is_none());
    assert_eq!(harness.app.doc.camera, destination);
}

#[test]
fn exploded_design_inspection_is_read_only_and_restores_camera_and_selection() {
    let mut h = UiHarness::new();
    h.app.doc = crate::project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup"))
        .unwrap();
    let mut model = h.app.doc.model.clone();
    let camera = h.app.doc.camera.clone();
    let button = h.label_in(tr!("design.exploded_view"), h.app.viewport);
    h.click(button);
    for _ in 0..36 { h.frame(vec![]); }
    assert!(h.app.design_exploded());
    let mut storage = MemoryStorage::default();
    h.app
        .persist_inspector_changes(&h.ctx, Some(&mut storage), false);
    let mut restored = BenchUpApp::with_document(h.app.doc.clone(), None, true);
    restored.doc.display.design_exploded = false;
    restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
    assert!(restored.design_exploded());
    let viewport = h.app.viewport;
    let pose = h.app.exploded_model().unwrap();
    let part = pose.objects.values().find(|o| o.name == "Back").unwrap().id;
    let (lo, hi) = pose.selection_bounds(&BTreeSet::from([part])).unwrap();
    let view = &h.app.inspection_camera.as_ref().unwrap().1;
    let pixel = view.project((lo + hi) * 0.5, dv(viewport.size())).unwrap();
    assert_eq!(h.app.doc.model, model);
    h.click(viewport.min + pv(pixel));
    let selection = BTreeSet::from([part]);
    assert_eq!(h.app.selected, selection);
    // Selecting a nested board sets the selection scope to its assembly.
    model.edit_context = Some(model.parent(part).unwrap());
    assert_eq!(h.app.doc.model, model);
    for key in [Key::Delete, Key::R, Key::Escape] {
        let _ = h.ctx.run_test_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |ui| h.app.keyboard(ui.ctx()),
        );
        assert_eq!(h.app.doc.display.design_exploded, key != Key::Escape);
        assert_eq!(h.app.tool, Tool::Select);
        assert_eq!(h.app.doc.model, model);
        assert_eq!(h.app.selected, selection);
        assert_eq!(h.app.doc.camera, camera);
        assert!(!h.app.project.modified);
    }
}

#[test]
fn exploded_design_needs_separate_parts() {
    let mut h = UiHarness::new();
    let button = h.label_in(tr!("design.exploded_view"), h.app.viewport);
    h.click(button);
    assert!(!h.app.design_exploded());
    assert!(h.app.notice.is_some());
}

#[test]
fn exploded_design_navigation_and_reassembly_use_the_inspection_camera_only() {
    let mut h = UiHarness::new();
    h.app.doc = crate::project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup"))
        .unwrap();
    let original = h.app.doc.camera.clone();
    let button = h.label_in(tr!("design.exploded_view"), h.app.viewport);
    h.click(button);
    for _ in 0..36 { h.frame(vec![]); }
    let from = h.app.viewport.center();
    let to = from + egui::vec2(60., 20.);
    let initial = h.app.inspection_camera.as_ref().unwrap().1.clone();
    h.pointer(from, egui::PointerButton::Primary, true);
    h.frame(vec![egui::Event::PointerMoved(to)]);
    h.pointer(to, egui::PointerButton::Primary, false);
    assert_ne!(h.app.inspection_camera.as_ref().unwrap().1, initial);
    assert_eq!(h.app.doc.camera, original);
    let exit = h.label_in(tr!("design.reassemble"), h.app.viewport);
    h.click(exit);
    assert!(h.app.design_exploded());
    for _ in 0..36 { h.frame(vec![]); }
    assert!(!h.app.design_exploded());
    assert!(h.app.inspection_camera.is_none());
    assert_eq!(h.app.doc.camera, original);
    assert!(!h.app.project.modified);
}

#[test]
fn exploded_design_animation_reverses_and_keeps_layout() {
    let mut h = UiHarness::new();
    h.app.doc = crate::project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup")).unwrap();
    let original = h.app.viewport;
    let button = h.label_in(tr!("design.exploded_view"), original);
    h.click(button);
    for _ in 0..12 { h.frame(vec![]); }
    let amount = h.app.inspection_separation;
    assert!((0.1..0.9).contains(&amount));
    assert_eq!(h.app.viewport, original);
    let model = h.app.inspection_render_model().unwrap();
    let exit = h.label_in(tr!("design.reassemble"), original);
    h.click(exit);
    for _ in 0..6 { h.frame(vec![]); }
    assert!(h.app.inspection_separation < amount);
    assert_eq!(h.app.viewport, original);
    assert_eq!(model.objects.len(), h.app.doc.model.objects.len());
    for _ in 0..36 { h.frame(vec![]); }
    assert!(!h.app.design_exploded());
    assert_eq!(h.app.viewport, original);
}

#[test]
fn exploded_design_retains_navigation_tools_and_blocks_editing() {
    let mut h = UiHarness::new();
    h.app.doc = crate::project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup")).unwrap();
    h.app.set_tool(Tool::Orbit);
    let rect = h.app.viewport;
    let button = h.label_in(tr!("design.exploded_view"), rect);
    h.click(button);
    for _ in 0..36 { h.frame(vec![]); }
    assert_eq!(h.app.tool, Tool::Orbit);
    for (tool, expected) in [
        (Tool::Select, Tool::Select),
        (Tool::Move, Tool::Select),
        (Tool::Orbit, Tool::Orbit),
        (Tool::PushPull, Tool::Orbit),
    ] {
        let pos = h.label_in(tool.label(), rect);
        h.click(pos);
        assert_eq!(h.app.tool, expected);
    }
    let rail = h.label_in(Tool::Orbit.label(), rect);
    for (y, expected) in [(60., Tool::Select), (-60., Tool::Orbit), (-60., Tool::Orbit)] {
        h.frame(vec![egui::Event::PointerMoved(rail), egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            source: egui::MouseWheelSource::Wheel,
            phase: egui::TouchPhase::Move,
            delta: egui::vec2(0., y),
            modifiers: egui::Modifiers::NONE,
        }]);
        assert_eq!(h.app.tool, expected);
    }
    let exit = h.label_in(tr!("design.reassemble"), rect);
    h.click(exit);
    for _ in 0..36 { h.frame(vec![]); }
    assert_eq!(h.app.tool, Tool::Orbit);
    h.app.set_tool(Tool::Move);
    let button = h.label_in(tr!("design.exploded_view"), rect);
    h.click(button);
    assert_eq!(h.app.tool, Tool::Select);
    assert!(h.app.design_exploded());
    h.app.switch_main_section(MainSection::Joinery, &h.ctx);
    assert!(!h.app.design_exploded());
    assert!(h.app.inspection_camera.is_none());
    h.app.switch_main_section(MainSection::Design, &h.ctx);
    assert!(h.app.design_exploded());
}
