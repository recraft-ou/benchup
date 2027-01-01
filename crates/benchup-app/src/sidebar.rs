use benchup_core::tr;
#[cfg(test)]
use crate::test_ui::ContextExt as _;
use super::*;
use benchup_core::{DisplaySettings, FaceStyle, Projection};
#[cfg(test)]
use benchup_core::{AngleUnit, AreaUnit, LengthUnit, VolumeUnit};

#[path = "view_controls.rs"]
mod view_controls;
pub(super) use view_controls::DisplayMenuTab;

#[path = "outliner.rs"]
mod outliner;
pub(super) use outliner::{OutlinerCache, PartSize, PartsGrouping, format_part_size, part_shape_label};

#[path = "sidebar_list.rs"]
mod list_section;
pub(super) use list_section::{ListSearch, SidebarList, search_field};

#[path = "inspector_docking.rs"]
mod docking;
pub(super) use docking::{
    DockSection, InspectorLayout, InspectorSide, SectionContents, SidebarDocking, SidebarLayout,
    show_docked_sidebar,
};
#[cfg(test)]
pub(super) use docking::stage_side_widths;

const ORDER_PREFERENCE_KEY: &str = "benchup.inspector-order.v1";

const PREFERENCE_KEY: &str = "benchup.inspector.v1";
const OUTLINER_SEARCH_ID: &str = "outliner_search";

pub(super) use benchup_core::camera::OrbitOrigin;

// Persist the whole settings object: new DisplaySettings fields automatically
// participate, while serde defaults keep older preferences compatible.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct InspectorPreferences {
    joinery: joinery::Preferences,
    router: router::Preferences,
    fasteners: fasteners::Preferences,
    sharing: sharing::Preferences,
    account_open: bool,
    account_menu_open: bool,
    general: settings::GeneralSettings,
    visible: bool,
    width: f32,
    docking: Option<docking::DockLayout<InspectorSection>>,
    left_width: f32,
    left_docking: Option<docking::DockLayout<InspectorSection>>,
    drawings: drawings::Preferences,
    drawings_sidebar: SidebarDocking<drawings::Section>,
    #[serde(default)]
    drawings_sidebar_version: u8,
    /// The Cut list stage's own sidebar layout, separate from Design's.
    plan_sidebar: SidebarDocking<plan_stage::Section>,
    plan_options: plan_stage::Preferences,
    assembly_sidebar: SidebarDocking<assembly_stage::Section>,
    assembly_options: assembly_stage::Options,
    cnc_sidebar: SidebarDocking<cnc_stage::Section>,
    #[serde(default)]
    cnc_sidebar_version: u8,
    cnc_angles: Option<[f64; 2]>,
    cnc_selection: bool,
    cnc_options: cnc_stage::Preferences,
    cut_list_sidebar: SidebarDocking<cut_list_stage::CutListSection>,
    estimate_sidebar: SidebarDocking<estimate_stage::Section>,
    joinery_sidebar: SidebarDocking<joinery_stage::JoinerySection>,
    checks: design_checks::Preferences,
    checks_sidebar: SidebarDocking<design_checks::Section>,
    shaping_sidebar: SidebarDocking<shaping_stage::ShapingSection>,
    component_filter: String,
    outliner_filter: String,
    shaping_filter: String,
    sharp_edges_filter: String,
    parts_grouping: Option<PartsGrouping>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parts_by_material: Option<bool>,
    shortcut_filter: String,
    image: image_tools::Preferences,
    paint_color: [u8; 3],
    paint_target: PaintTarget,
    tools: ToolPreferences,
    orbit_origin: OrbitOrigin,
    tool_rail_order: Vec<Tool>,
    tool_rail_order_revision: u32,
    rail_groups: Vec<tool_rail::RailGroup>,
    #[serde(
        default,
        with = "rail_separator_slots",
        skip_serializing_if = "Option::is_none"
    )]
    tool_rail_separators: Option<Vec<usize>>,
    snapping: Option<SnappingPreferences>,
    cutting_plan: CuttingPlanPreferences,
    time_estimates: time_estimates::Settings,
    joinery_rates: time_estimates::JoineryRates,
    router_rates: time_estimates::RouterRates,
    estimate_pricing: time_estimates::Pricing,
    estimate_operation_allowances: time_estimates::OperationAllowances,
    estimate_category: time_estimates::BreakdownCategory,
    quote_options: time_estimates::QuoteOptions,
    estimate_quote: bool,
    finish_product_filters: std::collections::BTreeMap<String, String>,
    stock_material_filter: String,
    material_brush: Option<materials_sidebar::Brush>,
    material_tool: Option<material_tools::MaterialTool>,
    material_grain: material_tools::GrainChoice,
    material_tool_filter: String,
    material_stock_filter: String,
    sketch_stock_id: Option<benchup_core::MaterialId>,
    sketch_stock_lock_overrides: std::collections::BTreeMap<benchup_core::MaterialId, stock_settings::DimensionLockOverrides>,
    wood_type_filters: std::collections::BTreeMap<String, String>,
    last_seen_release_notes: Option<String>,
    display: Option<DisplaySettings>,
    display_menu_open: bool,
    display_menu_tab: DisplayMenuTab,
    units_menu_open: bool,
    grid_menu_open: bool,
    variables_menu_open: bool,
    constraint_variables_tab: bool,
    constraint_source_mode: parametric::PickMode,
    constraint_reference_mode: parametric::PickMode,
    constraint_geometry_reference_mode: Option<parametric::PickMode>,
    constraint_sheet_position: Option<[f32; 2]>,
    tags_menu_open: bool,
    component_library_open: bool,
    camera: Option<CameraPreferences>,
    screenshot: crate::screenshots::Settings,
    project_start_open: bool,
    start_units_chosen: bool,
    recent_projects: Vec<projects::RecentProject>,
    import_format: String,
    export_stl: bool,
    face_svg_separate: bool,
    sections: std::collections::BTreeMap<String, bool>,
    section_aliases: std::collections::BTreeMap<String, String>,
    scroll_positions: std::collections::BTreeMap<String, [f32; 2]>,
    modal_sizes: std::collections::BTreeMap<String, [f32; 2]>,
    agent_setup_tab: agent_link::SetupTab,
    main_section: MainSection,
}

// Keep the saved list format while distinguishing an omitted field from an empty list.
mod rail_separator_slots {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub(super) fn serialize<S: Serializer>(
        slots: &Option<Vec<usize>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        slots.as_deref().unwrap_or_default().serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Vec<usize>>, D::Error> {
        Vec::deserialize(deserializer).map(Some)
    }
}

impl Default for InspectorPreferences {
    fn default() -> Self {
        Self {
            joinery: Default::default(),
            router: Default::default(),
            fasteners: Default::default(),
            sharing: Default::default(),
            account_open: false,
            account_menu_open: false,
            display_menu_open: false,
            display_menu_tab: DisplayMenuTab::default(),
            units_menu_open: false,
            grid_menu_open: false,
            variables_menu_open: false,
            constraint_variables_tab: false,
            constraint_source_mode: Default::default(),
            constraint_reference_mode: Default::default(),
            constraint_geometry_reference_mode: None,
            constraint_sheet_position: None,
            tags_menu_open: false,
            component_library_open: false,
            general: Default::default(),
            visible: true,
            width: 300.,
            docking: None,
            left_width: 300.,
            left_docking: None,
            drawings: Default::default(),
            drawings_sidebar: Default::default(),
            drawings_sidebar_version: 1,
            plan_sidebar: Default::default(),
            plan_options: Default::default(),
            assembly_sidebar: Default::default(),
            assembly_options: Default::default(),
            cnc_sidebar: Default::default(),
            cnc_sidebar_version: 1,
            cnc_angles: None,
            cnc_selection: false,
            cnc_options: Default::default(),
            cut_list_sidebar: Default::default(),
            estimate_sidebar: Default::default(),
            joinery_sidebar: Default::default(),
            checks: Default::default(),
            checks_sidebar: Default::default(),
            shaping_sidebar: Default::default(),
            component_filter: String::new(),
            outliner_filter: String::new(),
            shaping_filter: String::new(),
            sharp_edges_filter: String::new(),
            parts_grouping: None,
            parts_by_material: None,
            shortcut_filter: String::new(),
            image: Default::default(),
            paint_color: [195, 96, 67],
            paint_target: PaintTarget::default(),
            tools: ToolPreferences::default(),
            orbit_origin: OrbitOrigin::default(),
            tool_rail_order: Tool::RAIL.to_vec(),
            tool_rail_order_revision: 0,
            rail_groups: Vec::new(),
            tool_rail_separators: None,
            snapping: None,
            cutting_plan: CuttingPlanPreferences::default(),
            time_estimates: Default::default(),
            joinery_rates: Default::default(),
            router_rates: Default::default(),
            estimate_pricing: Default::default(),
            estimate_operation_allowances: Default::default(),
            estimate_category: Default::default(),
            quote_options: Default::default(),
            estimate_quote: false,
            finish_product_filters: Default::default(),
            stock_material_filter: String::new(),
            material_brush: None,
            material_tool: None,
            material_grain: Default::default(),
            material_tool_filter: String::new(),
            material_stock_filter: String::new(),
            sketch_stock_id: None,
            sketch_stock_lock_overrides: Default::default(),
            wood_type_filters: Default::default(),
            last_seen_release_notes: None,
            display: None,
            camera: None,
            screenshot: Default::default(),
            project_start_open: false,
            start_units_chosen: false,
            recent_projects: Vec::new(),
            import_format: "skp".into(),
            export_stl: false,
            face_svg_separate: false,
            sections: Default::default(),
            section_aliases: Default::default(),
            scroll_positions: Default::default(),
            modal_sizes: Default::default(),
            agent_setup_tab: Default::default(),
            main_section: MainSection::default(),
        }
    }
}

// Remember tool choices and reusable options, never an in-progress operation or
// model-specific selection. Defaults also apply to partially saved settings.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct ToolPreferences {
    active: Tool,
    drawing: Tool,
    measurement: Tool,
    solid: Tool,
    advanced: Tool,
    polygon_sides: usize,
    push_pull_new_faces: bool,
    move_copy: bool,
    create_guides: bool,
    guide_marks: bool,
    chain: benchup_core::ChainSettings,
    chain_timbers: chain_placing::ChainTimberSettings,
    lath: lath_editing::LathSettings,
    bevel_angle: String,
    compass: compass_tool::CompassSettings,
    knekts: benchup_core::KnektSettings,
    walk_sitting: bool,
    axis_lock: Option<Axis>,
    second_axis_lock: Option<Axis>,
}

#[cfg(test)]
mod guide_preference_tests {
    use super::*;
    #[derive(Default)]
    struct Storage {
        values: std::collections::BTreeMap<String, String>,
        flushed: bool,
    }
    impl eframe::Storage for Storage {
        fn get_string(&self, key: &str) -> Option<String> { self.values.get(key).cloned() }
        fn set_string(&mut self, key: &str, value: String) { self.values.insert(key.into(), value); }
        fn remove_string(&mut self, key: &str) { self.values.remove(key); }
        fn flush(&mut self) { self.flushed = true; }
    }

    #[test]
    fn drawings_tolerance_order_migrates_once_and_respects_manual_reordering() {
        use drawings::Section::{Annotations, Set, TitleBlock, Tolerances, Views};
        let mut storage = Storage::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut old = InspectorPreferences::default();
        let mut layout = SidebarLayout::restore_stage(&old.drawings_sidebar);
        let Some(docking::DockLayout::Stack { sections, .. }) = &mut layout.dock else { panic!() };
        assert_eq!(sections.as_slice(), [Views, Set, TitleBlock, Tolerances, Annotations]);
        sections.swap(3, 4);
        old.drawings_sidebar = layout.saved();
        eframe::set_value(&mut storage, PREFERENCE_KEY, &old);
        let raw = storage.values.get_mut(PREFERENCE_KEY).unwrap();
        *raw = raw.replace("drawings_sidebar_version:1,", "");
        assert!(!raw.contains("drawings_sidebar_version"));
        let ctx = egui::Context::default();
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(app.drawings_sidebar.areas(InspectorSide::Right)[0], [Views, Set, TitleBlock, Tolerances, Annotations]);
        app.drawings_sidebar = layout;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        app.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(app.drawings_sidebar.areas(InspectorSide::Right)[0], [Views, Set, TitleBlock, Annotations, Tolerances]);
    }

    #[test]
    fn turning_the_view_waits_for_the_next_regular_save() {
        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        storage.flushed = false;
        app.doc.camera.yaw += 0.3;
        app.doc.camera.pitch += 0.1;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(!storage.flushed, "an orbit must not rewrite the settings on every frame");
        eframe::App::save(&mut app, &mut storage);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(CameraPreferences::capture(&restored.doc.camera), CameraPreferences::capture(&app.doc.camera));
        storage.flushed = false;
        app.doc.camera.fov += 0.1;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed, "a chosen field of view is still saved at once");
    }

    #[test]
    fn drawings_preferences_persist_without_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        crate::test_ui::add_part(&mut app.doc.model);
        let legacy: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy.drawings, drawings::Preferences::default());
        let defaults = serde_json::to_value(&legacy.drawings).unwrap();
        assert_eq!(defaults["drawing_tool"], "select");
        assert_eq!(defaults["grid_snap"], true);
        assert_eq!(defaults["export_scope"], "all");
        let missing: InspectorPreferences = serde_json::from_str(r#"{"drawings":{"grid_mm":6}}"#).unwrap();
        assert_eq!(serde_json::to_value(&missing.drawings).unwrap()["grid_snap"], true);
        let legacy_display: InspectorPreferences = serde_json::from_str(r#"{"display":{}}"#).unwrap();
        assert!(legacy_display.display.unwrap().drawing_part_indicators);
        app.main_section = MainSection::Drawings;
        let prefs = serde_json::from_str(r#"{"paper":"Letter","export_scope":"current","sheet_filter":"elevation","filter":"rail","landscape":false,"zoom":200,"pan":{"x":0.125,"y":-0.25},"units":"inches","fraction":"fractional","fractional_precision":32,"length_precision":2,"angle_precision":1,"drawing_tool":"baseline","edit_view":8,"grid_visible":false,"grid_mm":7.0,"grid_snap":false,"object_machining":{"joinery":false,"shaping":true}}"#).unwrap();
        app.drawings.preferences = prefs;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        storage.flushed = false;
        app.doc.display.drawing_part_indicators = false;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        crate::test_ui::add_part(&mut restored.doc.model);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.main_section, MainSection::Drawings);
        assert_eq!(restored.drawings.preferences, app.drawings.preferences);
        let saved = serde_json::to_value(&restored.drawings.preferences).unwrap();
        assert!(saved.get("object_machining").is_none());
        assert_eq!(saved["fractional_precision"], 32);
        assert_eq!(saved["length_precision"], 2);
        assert_eq!(saved["angle_precision"], 1);
        assert_eq!(saved["drawing_tool"], "baseline");
        assert_eq!(saved["export_scope"], "current");
        assert!(saved.get("last_annotation").is_none());
        app.drawings.preferences = serde_json::from_str(r#"{"drawing_tool":"part_indicator"}"#).unwrap();
        storage.flushed = false;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed && !app.project.modified);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(serde_json::to_value(&restored.drawings.preferences).unwrap()["drawing_tool"], "part_indicator");
        let mut old: drawings::Preferences = serde_json::from_str(
            r#"{"drawing_tool":"pan","last_annotation":"radius"}"#,
        ).unwrap();
        old.restore_method();
        assert_eq!(serde_json::to_value(old).unwrap()["drawing_tool"], "radius");
        assert_eq!(saved["edit_view"], 8);
        assert!(saved.get("grid_visible").is_none());
        assert_eq!(saved["grid_mm"], 7.);
        assert_eq!(saved["grid_snap"], false);
        assert!(!restored.doc.display.drawing_part_indicators);
        restored.replace_project(Document::default(), None, &ctx);
        assert!(!restored.doc.display.drawing_part_indicators);
    }

    #[test]
    fn section_views_restore_from_project_before_unrelated_camera_defaults() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.doc.camera.distance = 45.;
        app.doc.display.grain_direction = false;
        let design = SectionView::capture(&app.doc, app.orbit_origin);
        app.switch_main_section(MainSection::Shaping, &ctx);
        app.doc.camera.target = DVec3::new(1., 2., 3.);
        app.doc.camera.distance = 3.;
        app.doc.camera.fov = 0.8;
        app.doc.camera.projection = Projection::Parallel;
        app.doc.camera.set_standard_view(benchup_core::StandardView::Right);
        app.doc.display.x_ray = true;
        app.orbit_origin = OrbitOrigin::Focused;
        app.doc.orbit_focus = Some(DVec3::Z);
        let shaping = SectionView::capture(&app.doc, app.orbit_origin);
        let mut storage = Storage::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        let bytes = crate::project_files::encode(&serde_json::to_string(&app.doc).unwrap()).unwrap();
        let doc = crate::project_files::decode(&bytes).unwrap();
        let mut restored = BenchUpApp::with_document(doc, None, true);
        restored.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(restored.main_section, MainSection::Shaping);
        assert_eq!(SectionView::capture(&restored.doc, restored.orbit_origin), shaping);
        restored.switch_main_section(MainSection::Design, &ctx);
        assert_eq!(SectionView::capture(&restored.doc, restored.orbit_origin), design);

        let mut other = Document::default();
        other.camera.distance = 72.;
        restored.replace_project(other, None, &ctx);
        restored.switch_main_section(MainSection::Shaping, &ctx);
        assert_eq!(restored.doc.camera.distance, 72.);
        assert_eq!(restored.doc.orbit_focus, None);
        assert!(!restored.doc.display.x_ray);
    }

    #[test]
    fn main_section_defaults_and_persists_without_model_edits() {
        #[derive(serde::Deserialize)]
        struct SavedSelection {
            main_section: MainSection,
        }

        let legacy: InspectorPreferences = serde_json::from_str(r#"{"preparation_menu_open":true}"#).unwrap();
        assert_eq!(legacy.main_section, MainSection::Design);

        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        crate::test_ui::add_part(&mut app.doc.model);
        assert_eq!(app.main_section, MainSection::Design);
        for section in MainSection::NUMBERED.into_iter().chain(MainSection::PLANNING) {
            app.main_section = section;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let saved: SavedSelection = eframe::get_value(&storage, PREFERENCE_KEY).unwrap();
            assert_eq!(saved.main_section, section);
            let mut restored = BenchUpApp::with_document(app.doc.clone(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.main_section, section);
        }
    }

    #[test]
    fn saved_plan_view_opens_in_design_and_preserves_preferences() {
        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let saved = InspectorPreferences {
            main_section: MainSection::Plan,
            plan_options: serde_json::from_value(serde_json::json!({"step": "cut"})).unwrap(),
            ..Default::default()
        };
        eframe::set_value(&mut storage, PREFERENCE_KEY, &saved);

        let mut doc = Document::default();
        crate::test_ui::add_part(&mut doc.model);
        for initial in [Document::default(), doc.clone()] {
            let mut app = BenchUpApp::with_document(initial, None, true);
            app.restore_inspector_preferences(&ctx, Some(&storage));
            assert_eq!(app.main_section, MainSection::Design);
            assert_eq!(app.plan_options, saved.plan_options);
            app.replace_project(doc.clone(), None, &ctx);
            assert_eq!(app.main_section, MainSection::Design);
        }
    }

    #[test]
    fn planning_tabs_fall_back_without_overwriting_the_last_valid_section() {
        let ctx = egui::Context::default();
        let mut valid = Document::default();
        crate::test_ui::add_part(&mut valid.model);
        for section in MainSection::PLANNING {
            let mut storage = Storage::default();
            let mut app = BenchUpApp::with_document(valid.clone(), None, true);
            app.switch_main_section(section, &ctx);
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            let mut empty = BenchUpApp::with_document(Document::default(), None, true);
            empty.restore_inspector_preferences(&ctx, Some(&storage));
            assert_eq!(empty.main_section, MainSection::Design);
            empty.inspector = !empty.inspector;
            empty.persist_inspector_changes(&ctx, Some(&mut storage), false);
            let mut restored = BenchUpApp::with_document(valid.clone(), None, true);
            restored.restore_inspector_preferences(&ctx, Some(&storage));
            assert_eq!(restored.main_section, section);
            restored.replace_project(Document::default(), None, &ctx);
            assert_eq!(restored.main_section, MainSection::Design);
            restored.replace_project(valid.clone(), None, &ctx);
            assert_eq!(restored.main_section, section);
            empty.switch_main_section(MainSection::Shaping, &ctx);
            empty.replace_project(valid.clone(), None, &ctx);
            assert_eq!(empty.main_section, MainSection::Shaping);
        }
    }

    #[test]
    fn cnc_view_precedes_parts_once_and_respects_later_docking() {
        use cnc_stage::Section::{Batch, Check, Frame, Operations, Parts, View};
        let restore = |value| {
            let saved: SidebarDocking<cnc_stage::Section> = serde_json::from_value(value).unwrap();
            SidebarLayout::restore_stage(&saved)
        };
        let old = restore(serde_json::json!({
            "left": {"Stack":{"id":0,"sections":["batch","parts"]}},
            "right": {"Stack":{"id":0,"sections":["operations","frame"]}}
        }));
        assert_eq!(old.areas(InspectorSide::Left), vec![vec![Batch, View, Parts]]);
        let moved = restore(serde_json::json!({
            "left": {"Stack":{"id":0,"sections":["batch","parts"]}},
            "right": {"Stack":{"id":0,"sections":["operations","view","frame"]}}
        }));
        assert_eq!(moved.areas(InspectorSide::Left), vec![vec![Batch, Parts]]);
        assert_eq!(moved.areas(InspectorSide::Right), vec![vec![Operations, View, Frame, Check]]);
    }

    #[test]
    fn cnc_layout_moves_above_part_details_once() {
        use cnc_stage::Section::{Batch, Check, Frame, Operations};
        let mut storage = Storage::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut old = InspectorPreferences::default();
        let mut layout = SidebarLayout::restore_stage(&old.cnc_sidebar);
        let Some(docking::DockLayout::Stack { sections, .. }) = &mut layout.dock else { panic!() };
        assert_eq!(sections.as_slice(), [Batch, Operations, Frame, Check]);
        sections[..3].rotate_left(1);
        old.cnc_sidebar = layout.saved();
        old.cnc_sidebar_version = 0;
        eframe::set_value(&mut storage, PREFERENCE_KEY, &old);
        let ctx = egui::Context::default();
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(app.cnc_sidebar.areas(InspectorSide::Right)[0], [Batch, Operations, Frame, Check]);
        app.cnc_sidebar = layout;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        app.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(app.cnc_sidebar.areas(InspectorSide::Right)[0], [Operations, Frame, Batch, Check]);
    }

    #[test]
    fn design_checks_restore_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let legacy: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(!legacy.checks.active);
        assert!(app.doc.display.check_markers);
        app.open_design_checks();
        app.doc.display.check_markers = false;
        app.doc.display.check_x_ray = true;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed && !app.project.modified);
        let mut reopened = BenchUpApp::with_document(Document::default(), None, true);
        reopened.restore_inspector_preferences(&ctx, Some(&storage));
        assert!(reopened.checking_design());
        assert!(!reopened.doc.display.check_markers);
        assert!(reopened.doc.display.check_x_ray);
        assert_eq!(reopened.checks_sidebar.saved(), app.checks_sidebar.saved());
    }

    #[test]
    fn assembly_preferences_persist_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(old.assembly_options, assembly_stage::Options::default());
        assert_eq!(app.assembly.navigation(), Some(Tool::Select));
        app.assembly_navigation(Tool::Move);
        app.assembly.options.angles = Some([0.75, 0.4]);
        app.assembly.options.mode = assembly_stage::Mode::Motion;
        let mut options = serde_json::to_value(&app.assembly.options).unwrap();
        assert_eq!(options["catalog"]["items"].as_array().unwrap().len(),9);
        options["catalog"]["items"][0]["price"] = serde_json::json!(8.25);
        for key in ["product_view", "placement_view"] {
            assert_eq!(options[key]["zoom"], 1.);
            options[key]["angles"] = serde_json::json!([1.4, 0.2]);
            options[key]["zoom"] = serde_json::json!(1.8);
        }
        options["handle_face"] = serde_json::json!(5);
        options["handle_alignment"] = serde_json::json!([{"End": 32.0}, {"Start": 18.0}]);
        options["vertical"] = serde_json::json!(true);
        options["library_open"] = serde_json::json!(true);
        options["library_query"] = serde_json::json!("hinge");
        options["catalog_query"] = serde_json::json!("steel");
        options["catalog"]["filter"] = serde_json::json!("Lid");
        options["catalog"]["preferred"][0] = serde_json::json!(2);
        for (key, value) in [
            ("lid_step",serde_json::json!(2)), ("lid_edge",serde_json::json!(3)),
            ("lid_count",serde_json::json!(3)), ("lid_gap",serde_json::json!(35.)),
            ("lid_limit",serde_json::json!(75.)), ("lid_face",serde_json::json!(1)),
            ("lid_steel",serde_json::json!(true)), ("lid_model",serde_json::json!(true)),
            ("lid_shelf",serde_json::json!(true)), ("lid_drill",serde_json::json!(false)),
        ] {options[key] = value;}
        app.assembly.options = serde_json::from_value(options).unwrap();
        app.main_section = MainSection::Assembly;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed && !app.project.modified);
        let mut reopened = BenchUpApp::with_document(Document::default(), None, true);
        reopened.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(reopened.assembly.options, app.assembly.options);
        assert_eq!(reopened.assembly.navigation(), Some(Tool::Move));
        assert_eq!(
            reopened.assembly_sidebar.saved(),
            app.assembly_sidebar.saved()
        );
    }

    #[test]
    fn cnc_preferences_persist_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(!old.cnc_selection);
        assert_eq!(old.cnc_angles, None);
        app.doc.display.cnc_exploded = true;
        app.doc.display.cnc_operations = false;
        app.cnc_options.single = true;
        app.cnc_options.grid_snap = false;
        app.cnc_options.grid_mm = 15.;
        app.cnc_options.machine = [950., 1200.];
        app.cnc_angles = Some([0.75, 0.4]);
        app.cnc_selection = true;
        app.main_section = MainSection::Cnc;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed && !app.project.modified);
        let mut reopened = BenchUpApp::with_document(Document::default(), None, true);
        reopened.restore_inspector_preferences(&ctx, Some(&storage));
        assert!(reopened.cnc_selection);
        assert!(reopened.doc.display.cnc_exploded);
        assert!(!reopened.doc.display.cnc_operations);
        assert_eq!(reopened.cnc_options, app.cnc_options);
        assert_eq!(reopened.cnc_angles, app.cnc_angles);
        assert_eq!(reopened.cnc_sidebar.saved(),app.cnc_sidebar.saved());
    }

    #[test]
    fn plan_stage_preferences_persist_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let legacy: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy.plan_options, plan_stage::Preferences::default());
        app.plan_options = serde_json::from_value(serde_json::json!({
            "step": "cut", "step_filter": "saw", "tools_view": true, "guided_cut": true, "ideal_tools": false, "available": ["measure", "track_saw"]
        })).unwrap();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        let mut reopened = BenchUpApp::with_document(Document::default(), None, true);
        reopened.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(reopened.plan_options, app.plan_options);
    }

    #[test]
    fn agent_setup_tab_defaults_and_saves_without_a_model_edit() {
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(old.agent_setup_tab, agent_link::SetupTab::ClaudeCode);
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = Storage::default();
        for tab in agent_link::SetupTab::ALL {
            app.agent_link.setup_tab = tab;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.agent_link.setup_tab, tab);
            storage.flushed = false;
        }
    }

    #[test]
    fn reference_volume_menu_options_save_without_model_edits() {
        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        for visible in [true, false] {
            app.general_settings.volume.visible = visible;
            app.general_settings.volume.entries[0].size_m = [0.3, 0.2, 0.4];
            app.general_settings.volume.hotkey = Some("V".into());
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.general_settings.volume, app.general_settings.volume);
        }
    }

    #[test]
    fn reference_volume_catalog_saves_selection_edits_and_removals_without_model_edits() {
        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.general_settings.volume.add_entry();
        let id = app.general_settings.volume.entries[1].id;
        app.general_settings.volume.entries[1].name = "Room".into();
        app.general_settings.volume.entries[1].size_m = [3., 4., 2.5];
        app.general_settings.volume.toggle_entry(id);
        for stage in 0..4 {
            if stage == 1 { app.general_settings.volume.toggle(); }
            if stage == 2 { app.general_settings.volume.remove_entry(1); }
            if stage == 3 { app.general_settings.volume.remove_entry(id); }
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.general_settings.volume, app.general_settings.volume);
        }
    }

    #[test]
    fn tool_rail_separators_default_and_restore_without_model_edits() {
        let legacy: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(legacy.tool_rail_separators.is_none());
        let legacy_with_width: InspectorPreferences =
            serde_json::from_str(r#"{"tool_rail_width":148,"tool_rail_separators":[]}"#).unwrap();
        assert_eq!(legacy_with_width.tool_rail_separators, Some(Vec::new()));
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = Storage::default();
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(app.main_section, MainSection::Design);
        assert_eq!(
            app.tool_rail_order,
            [
                Tool::Select,
                Tool::Line, // Sketch group
                Tool::Orbit,
                Tool::PushPull,
                Tool::Move,
                Tool::Rotate,
                Tool::TapeMeasure,
                Tool::Scale, // Advanced group
            ]
        );
        assert_eq!(app.tool_rail_separators, [3, 6]);
        assert!(tool_rail::valid_layout(&app.tool_rail_order, &app.rail_groups));
        // Include both outer boundaries and a separator between tools.
        app.tool_rail_separators = vec![0, 2, Tool::RAIL.len()];
        app.reorder_rail_tool(Tool::Move, 0);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.tool_rail_separators, app.tool_rail_separators);
        assert_eq!(restored.tool_rail_order, app.tool_rail_order);

        storage.flushed = false;
        app.tool_rail_separators.remove(1);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.tool_rail_separators, vec![0, Tool::RAIL.len()]);
        assert!(!app.project.modified);
    }

    #[test]
    fn customized_rail_members_and_empty_groups_round_trip_without_model_edits() {
        use tool_rail::{RailDrag::*, RailDrop::*};
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = Storage::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        for (source, target) in [
            (Member(Tool::Offset), Boundary(4)),
            (Slot(Tool::PushPull), Group(Tool::Move, 1)),
            (Member(Tool::Move), Group(Tool::Scale, 0)),
            (Member(Tool::PushPull), Group(Tool::Scale, 1)),
            (Member(Tool::Scale), Boundary(0)),
        ] {
            storage.flushed = false;
            app.drop_rail_tool(source, target);
            assert!(tool_rail::valid_layout(&app.tool_rail_order, &app.rail_groups));
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            let mut fresh = BenchUpApp::with_document(Document::default(), None, true);
            fresh.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(fresh.rail_groups, app.rail_groups);
            assert_eq!(fresh.tool_rail_order, app.tool_rail_order);
            assert_eq!(fresh.tool_rail_separators, app.tool_rail_separators);
            assert_eq!(fresh.tool, Tool::Select);
            assert!(!app.project.modified);
        }
        assert_eq!(app.rail_groups.len(), 2);
    }

    #[test]
    fn separator_moves_save_immediately_without_model_edits() {
        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.tool_rail_separators = vec![0, 2];
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        storage.flushed = false;
        app.reorder_rail_separator(0, Tool::RAIL.len());
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert_eq!(app.tool_rail_separators, vec![2, Tool::RAIL.len()]);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.tool_rail_separators, app.tool_rail_separators);
        assert_eq!(restored.tool_rail_order, app.tool_rail_order);
        // Moving onto an occupied boundary or moving a missing separator is a no-op.
        restored.reorder_rail_separator(2, Tool::RAIL.len());
        restored.reorder_rail_separator(1, 0);
        assert_eq!(restored.tool_rail_separators, app.tool_rail_separators);
    }

    #[test]
    fn restored_tool_rail_separators_discard_invalid_and_duplicate_boundaries() {
        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let preferences = InspectorPreferences {
            tool_rail_separators: Some(vec![Tool::RAIL.len() + 1, 2, 0, 2, usize::MAX]),
            ..Default::default()
        };
        eframe::set_value(&mut storage, PREFERENCE_KEY, &preferences);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(app.tool_rail_separators, vec![0, 2]);
    }

    #[test]
    fn consolidated_toolbar_migrates_boundaries_only_once() {
        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let legacy = InspectorPreferences {
            tool_rail_order: vec![Tool::Union, Tool::Move, Tool::Dimensions, Tool::TapeMeasure,
                Tool::PushPull, Tool::Select, Tool::Sketch],
            tool_rail_order_revision: 3,
            tool_rail_separators: Some(vec![1]),
            ..Default::default()
        };
        eframe::set_value(&mut storage, PREFERENCE_KEY, &legacy);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(&app.tool_rail_order[..3], &[Tool::Move, Tool::TapeMeasure, Tool::PushPull]);
        assert_eq!(app.tool_rail_separators, vec![0, 1, 2]);
        app.tool_rail_separators.clear();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert!(app.tool_rail_separators.is_empty());
    }

    #[test]
    fn hiding_erase_preserves_saved_tool_order_and_separator_boundaries() {
        use eframe::Storage as _;

        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        storage.set_string(
            PREFERENCE_KEY,
            "(tool_rail_order:[line,erase,select,orbit],tool_rail_order_revision:2,tool_rail_separators:[1,2,3,4])".to_owned(),
        );
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(
            &app.tool_rail_order[..3],
            &[Tool::Line, Tool::Select, Tool::Orbit]
        );
        assert!(!app.tool_rail_order.contains(&Tool::Erase));
        assert_eq!(app.tool_rail_separators, vec![1, 2, 3]);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);

        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.tool_rail_order, app.tool_rail_order);
        assert_eq!(restored.tool_rail_separators, app.tool_rail_separators);

        storage.set_string(
            PREFERENCE_KEY,
            "(tool_rail_order:[line,erase,select,orbit])".to_owned(),
        );
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.tool_rail_separators, tool_rail::DEFAULT_SEPARATORS);
    }

    #[test]
    fn retired_follow_me_preferences_restore_the_advanced_slot_as_scale() {
        use eframe::Storage as _;

        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        storage.set_string(
            PREFERENCE_KEY,
            "(tools:(active:follow_me,advanced:follow_me),follow_me:(roll:37.5,reverse:true),\
              tool_rail_order:[follow_me,move],tool_rail_order_revision:4)".into(),
        );
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(restored.tool, Tool::Scale);
        assert_eq!(restored.advanced_tool, Tool::Scale);
        assert_eq!(&restored.tool_rail_order[..2], &[Tool::Scale, Tool::Move]);
    }

    #[test]
    fn scale_and_offset_move_into_the_saved_advanced_slot() {
        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let legacy = InspectorPreferences {
            tool_rail_order: vec![
                Tool::Offset, Tool::Move, Tool::Scale, Tool::Scale, Tool::Select,
            ],
            tool_rail_order_revision: 2,
            tool_rail_separators: Some(vec![1, 3, 4, 5]),
            tools: ToolPreferences { active: Tool::Scale, ..Default::default() },
            ..Default::default()
        };
        eframe::set_value(&mut storage, PREFERENCE_KEY, &legacy);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(
            &app.tool_rail_order[..3],
            &[Tool::Move, Tool::Scale, Tool::Select]
        );
        assert_eq!(app.tool_rail_order.iter().filter(|&&t| t == Tool::Scale).count(), 1);
        assert!(!app.tool_rail_order.contains(&Tool::Offset));
        assert_eq!(app.tool_rail_separators, vec![0, 2, 3]);
        assert_eq!(app.tool, Tool::Scale);
        assert_eq!(app.advanced_tool, Tool::Scale);

        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        for tool in [Tool::Offset, Tool::Scale] {
            storage.flushed = false;
            app.set_tool(tool);
            app.set_tool(Tool::Select);
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.doc.history.is_empty());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.tool, Tool::Select);
            assert_eq!(restored.advanced_tool, tool);
            assert_eq!(restored.tool_rail_order, app.tool_rail_order);
            assert_eq!(restored.tool_rail_separators, app.tool_rail_separators);
        }
    }

    #[test]
    fn tool_rail_order_defaults_normalizes_and_persists_without_model_edits() {
        let legacy: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy.tool_rail_order, Tool::RAIL.to_vec());
        let normalized = normalized_tool_rail_order(&[Tool::Move, Tool::Move, Tool::Circle]);
        assert_eq!(normalized[0], Tool::Move);
        assert_eq!(normalized.len(), Tool::RAIL.len());
        assert!(!normalized.contains(&Tool::Circle));
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = Storage::default();
        app.reorder_rail_tool(Tool::Move, 0);
        assert_eq!(app.tool_rail_order[0], Tool::Move);
        app.reorder_rail_tool(Tool::Move, Tool::RAIL.len());
        assert_eq!(app.tool_rail_order.last(), Some(&Tool::Move));
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.tool_rail_order, app.tool_rail_order);
    }

    #[test]
    fn hiding_paint_and_wood_tools_preserves_saved_order_and_separators() {
        let ctx = egui::Context::default();
        for (order, separators) in [
            // Older layouts used Router as the shared Wood slot.
            (
                vec![Tool::Move, Tool::Router, Tool::Select, Tool::Scale],
                vec![1, 2, 4],
            ),
            (
                vec![
                    Tool::Move, Tool::WoodGlue, Tool::Paint, Tool::Select,
                    Tool::Router, Tool::Scale,
                ],
                vec![1, 3, 6],
            ),
        ] {
            let mut storage = Storage::default();
            let preferences = InspectorPreferences {
                tool_rail_order: order,
                tool_rail_order_revision: 2,
                tool_rail_separators: Some(separators),
                ..Default::default()
            };
            eframe::set_value(&mut storage, PREFERENCE_KEY, &preferences);
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.restore_inspector_preferences(&ctx, Some(&storage));
            assert_eq!(
                &app.tool_rail_order[..3],
                &[Tool::Move, Tool::Select, Tool::Scale]
            );
            for tool in [Tool::Paint, Tool::WoodGlue, Tool::Router] {
                assert!(!app.tool_rail_order.contains(&tool));
            }
            assert_eq!(app.tool_rail_separators, vec![1, 3]);

            app.reorder_rail_tool(Tool::Scale, 0);
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.tool_rail_order, app.tool_rail_order);
            assert_eq!(restored.tool_rail_separators, app.tool_rail_separators);
        }
    }

    #[test]
    fn image_defaults_tool_and_sections_persist_without_a_model_edit() {
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(old.image, image_tools::Preferences::default());
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = Storage::default();
        app.set_tool(Tool::Image);
        app.images.preferences.appearance = benchup_core::ImageSettings {
            fit: benchup_core::ImageFit::Cover, anchor: [0.2, 0.8], pan: [0.1, -0.3],
            zoom: 1.5, rotation: 15., opacity: 0.6, brightness: 0.9, contrast: 1.2,
            grayscale: true, flip_horizontal: true, flip_vertical: true,
            smoothing: false, double_sided: false,
        };
        app.images.preferences.offset = DVec3::new(1., 2., 3.);
        for key in ["reference_image_defaults", "reference_image_appearance"] {
            set_section_open(&ctx, key, false);
        }
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());
        let restored_ctx = egui::Context::default();
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert_eq!(restored.tool, Tool::Image);
        assert_eq!(restored.measurement_tool, Tool::Image);
        assert_eq!(restored.drawing_tool, Tool::Line);
        assert_eq!(restored.images.preferences, app.images.preferences);
        for key in ["reference_image_defaults", "reference_image_appearance"] {
            let id = egui::Id::unique(("test/image-section", key));
            restore_section(&restored_ctx, id, key, true);
            assert!(!egui::collapsing_header::CollapsingState::load_with_default_open(&restored_ctx, id, true).is_open());
        }
        restored.replace_project(Document::default(), None, &restored_ctx);
        assert_eq!(restored.images.preferences, app.images.preferences);
        assert!(restored.doc.model.reference_images.is_empty());
    }

    #[test]
    fn stock_moves_into_sketch_and_persists_as_the_last_drawing_tool() {
        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let legacy = InspectorPreferences {
            tool_rail_order: vec![Tool::Orbit, Tool::Sketch, Tool::Select, Tool::Line],
            tool_rail_order_revision: 4,
            tool_rail_separators: Some(vec![1, 2, 3]),
            tools: ToolPreferences { active: Tool::Sketch, drawing: Tool::Circle, ..Default::default() },
            ..Default::default()
        };
        eframe::set_value(&mut storage, PREFERENCE_KEY, &legacy);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(app.tool, Tool::Sketch);
        assert_eq!(app.drawing_tool, Tool::Sketch);
        assert_eq!(&app.tool_rail_order[..3], &[Tool::Orbit, Tool::Select, Tool::Line]);
        assert!(!app.tool_rail_order.contains(&Tool::Sketch));
        assert_eq!(app.tool_rail_separators, vec![1, 2]);

        app.set_tool(Tool::Select);
        app.reorder_rail_tool(Tool::Line, 0);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.tool, Tool::Select);
        assert_eq!(restored.drawing_tool, Tool::Sketch);
        assert_eq!(restored.tool_rail_order[0], Tool::Line);
        assert_eq!(restored.tool_rail_order, app.tool_rail_order);
        assert_eq!(restored.tool_rail_separators, app.tool_rail_separators);
    }

    #[test]
    fn legacy_image_choice_moves_to_the_text_menu_on_restore() {
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let legacy = ToolPreferences { drawing: Tool::Image, ..Default::default() };
        legacy.restore(&mut app);
        assert_eq!(app.tool, Tool::Select);
        assert_eq!(app.drawing_tool, Tool::Line);
        assert_eq!(app.measurement_tool, Tool::Image);
        let captured = ToolPreferences::capture(&app);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        captured.restore(&mut restored);
        assert_eq!(restored.measurement_tool, Tool::Image);
        assert_eq!(restored.drawing_tool, Tool::Line);
    }

    #[test]
    fn walk_dimensions_tool_and_posture_save_without_a_model_edit() {
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(old.general.walk, walk::Settings::default());
        assert!(!old.tools.walk_sitting);
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = Storage::default();
        app.set_tool(Tool::Walk);
        app.walk.sitting = true;
        app.general_settings.section = settings::Section::Navigation;
        app.general_settings.walk = walk::Settings { eye_height: 1.8, width: 0.6, depth: 0.4, ..Default::default() };
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.tool, Tool::Walk);
        assert!(restored.walk.sitting);
        assert!(restored.walk.person.is_none());
        assert_eq!(restored.general_settings.walk, app.general_settings.walk);
        assert_eq!(restored.general_settings.section, settings::Section::Navigation);
        restored.replace_project(Document::default(), None, &ctx);
        assert!(restored.walk.person.is_none());
        assert_eq!(restored.general_settings.walk, app.general_settings.walk);
    }

    #[test]
    fn saved_walk_tool_does_not_activate_outside_design() {
        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let preferences = InspectorPreferences {
            main_section: MainSection::Shaping,
            tools: ToolPreferences {
                active: Tool::Walk,
                walk_sitting: true,
                ..Default::default()
            },
            ..Default::default()
        };
        eframe::set_value(&mut storage, PREFERENCE_KEY, &preferences);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(restored.main_section, MainSection::Shaping);
        assert_eq!(restored.tool, Tool::Select);
        assert!(restored.walk.sitting);
        assert!(restored.walk.original_camera.is_none());
    }

    #[test]
    fn autosave_defaults_on_and_saves_without_a_model_edit() {
        let legacy: InspectorPreferences = serde_json::from_str(r#"{"general":{}}"#).unwrap();
        assert!(legacy.general.autosave);
        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        assert!(app.general_settings.autosave);
        for enabled in [false, true] {
            app.general_settings.autosave = enabled;
            app.general_settings.section = settings::Section::General;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.general_settings.autosave, enabled);
            assert_eq!(restored.general_settings.section, settings::Section::General);
        }
    }

    #[test]
    fn light_and_dark_themes_default_restore_and_save_without_a_model_edit() {
        use crate::color_theme::DEFAULT_THEME;
        let old: InspectorPreferences =
            serde_json::from_str(r#"{"general":{"middle_mouse_pan":true}}"#).unwrap();
        assert_eq!(old.general.color_themes(), ColorThemes::both(DEFAULT_THEME));
        let legacy: InspectorPreferences = serde_json::from_str(
            r#"{"general":{"light_theme":"benchup","dark_theme":"benchup"}}"#,
        )
        .unwrap();
        assert_eq!(legacy.general.color_themes(), ColorThemes::both(ColorTheme::Original));
        // A theme from a newer version must not discard the other preferences.
        let unknown: InspectorPreferences = serde_json::from_str(
            r#"{"general":{"middle_mouse_pan":true,"light_theme":"midnight","dark_theme":"workshop"}}"#,
        )
        .unwrap();
        assert_eq!(unknown.general.light_theme, DEFAULT_THEME);
        assert_eq!(unknown.general.dark_theme, ColorTheme::Workshop);
        assert!(unknown.general.middle_mouse_pan);

        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        assert_eq!(app.general_settings.color_themes(), ColorThemes::both(DEFAULT_THEME));
        let mut storage = Storage::default();
        for (light, dark) in [
            (ColorTheme::Workshop, ColorTheme::BenchUp),
            (ColorTheme::BenchUp, ColorTheme::Workshop),
            (ColorTheme::Original, ColorTheme::BenchUp),
            (ColorTheme::BenchUp, ColorTheme::Original),
            (ColorTheme::Blueprint, ColorTheme::Plum),
            (ColorTheme::Forest, ColorTheme::Blueprint),
            (ColorTheme::Plum, ColorTheme::Forest),
        ] {
            app.general_settings.light_theme = light;
            app.general_settings.dark_theme = dark;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            let restored_ctx = egui::Context::default();
            restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
            let themes = ColorThemes { light, dark };
            assert_eq!(restored.general_settings.color_themes(), themes);
            // The first frame already uses the restored themes.
            eframe::App::raw_input_hook(&mut restored, &restored_ctx, &mut Default::default());
            assert_eq!(ColorThemes::active(&restored_ctx), themes);
        }
    }

    #[test]
    fn hold_v_to_orbit_defaults_on_and_saves_without_a_model_edit() {
        let old: InspectorPreferences =
            serde_json::from_str(r#"{"general":{"middle_mouse_pan":true}}"#).unwrap();
        assert!(old.general.hold_v_to_orbit);
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        assert!(app.general_settings.hold_v_to_orbit);
        let mut storage = Storage::default();
        for enabled in [false, true] {
            app.general_settings.hold_v_to_orbit = enabled;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.general_settings.hold_v_to_orbit, enabled);
        }
    }

    #[test]
    fn hold_space_to_pan_defaults_on_and_saves_without_a_model_edit() {
        let old: InspectorPreferences =
            serde_json::from_str(r#"{"general":{"hold_v_to_orbit":false}}"#).unwrap();
        assert!(old.general.hold_space_to_pan);
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        assert!(app.general_settings.hold_space_to_pan);
        let mut storage = Storage::default();
        for enabled in [false, true] {
            app.general_settings.hold_space_to_pan = enabled;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.general_settings.hold_space_to_pan, enabled);
        }
    }

    #[test]
    fn walk_speed_defaults_and_saves_immediately_without_a_model_edit() {
        let old: InspectorPreferences = serde_json::from_str(
            r#"{"general":{"walk":{"eye_height":1.8,"width":0.6,"depth":0.4}}}"#,
        ).unwrap();
        assert_eq!(old.general.walk.speed_kmh, 6.);
        assert_eq!(old.general.walk.eye_height, 1.8);
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = Storage::default();
        for speed in [2., 6., 9.5] {
            app.general_settings.walk.speed_kmh = speed;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.general_settings.walk.speed_kmh, speed);
            restored.replace_project(Document::default(), None, &ctx);
            assert_eq!(restored.general_settings.walk.speed_kmh, speed);
        }
    }

    #[test]
    fn walk_look_sensitivity_defaults_and_saves_without_a_model_edit() {
        let old: InspectorPreferences = serde_json::from_str(
            r#"{"general":{"walk":{"speed_kmh":9,"eye_height":1.8}}}"#,
        ).unwrap();
        assert_eq!(old.general.walk.look_sensitivity, 0.65);
        assert_eq!(old.general.walk.speed_kmh, 9.);
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = Storage::default();
        for sensitivity in [0.25, 0.65, 1.5] {
            app.general_settings.walk.look_sensitivity = sensitivity;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.general_settings.walk.look_sensitivity, sensitivity);
            restored.replace_project(Document::default(), None, &ctx);
            assert_eq!(restored.general_settings.walk.look_sensitivity, sensitivity);
        }
    }

    #[test]
    fn push_pull_face_mode_defaults_and_saves_immediately_without_a_model_edit() {
        for json in ["{}", r#"{"tools":{}}"#] {
            let old: InspectorPreferences = serde_json::from_str(json).unwrap();
            assert!(!old.tools.push_pull_new_faces);
        }
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = Storage::default();
        app.set_tool(Tool::PushPull);
        for mode in [true, false] {
            app.push_pull_new_faces = mode;
            app.push_pull_modifier_down = true;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());

            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.tool, Tool::PushPull);
            assert_eq!(restored.push_pull_new_faces, mode);
            assert!(!restored.push_pull_modifier_down);
            assert!(restored.modeling.is_none());
            restored.set_tool(Tool::Select);
            restored.set_tool(Tool::PushPull);
            assert_eq!(restored.push_pull_new_faces, mode);
            restored.replace_project(Document::default(), None, &ctx);
            assert_eq!(restored.push_pull_new_faces, mode);
            assert!(!restored.project.modified);
        }
    }

    #[test]
    fn measure_gets_its_own_slot_and_remembers_a_custom_position() {
        let ctx = egui::Context::default();
        let mut storage = Storage::default();
        let legacy = InspectorPreferences {
            tool_rail_order: vec![Tool::Dimensions, Tool::Orbit, Tool::Select],
            tool_rail_order_revision: 2,
            tool_rail_separators: Some(vec![0, 1, 3]),
            tools: ToolPreferences {
                active: Tool::TapeMeasure,
                measurement: Tool::TapeMeasure,
                ..Default::default()
            },
            ..Default::default()
        };
        eframe::set_value(&mut storage, PREFERENCE_KEY, &legacy);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(app.tool, Tool::TapeMeasure);
        assert_eq!(app.measurement_tool, Tool::Dimensions);
        assert_eq!(
            &app.tool_rail_order[..4],
            &[Tool::TapeMeasure, Tool::Orbit, Tool::Select, Tool::Line]
        );
        assert_eq!(app.tool_rail_separators, vec![0, 1, 3]);

        app.reorder_rail_tool(Tool::TapeMeasure, Tool::RAIL.len());
        app.set_tool(Tool::Protractor);
        app.set_tool(Tool::TapeMeasure);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.tool_rail_order.last(), Some(&Tool::TapeMeasure));
        assert_eq!(restored.tool_rail_order, app.tool_rail_order);
        assert_eq!(restored.tool_rail_separators, app.tool_rail_separators);
        assert_eq!(restored.tool, Tool::TapeMeasure);
        assert_eq!(restored.measurement_tool, Tool::Protractor);
        assert_eq!(restored.advanced_tool, Tool::Protractor);
    }

    #[test]
    fn guide_mode_defaults_and_saves_immediately_without_a_model_edit() {
        let older: ToolPreferences = serde_json::from_str(r#"{"measurement":"tape_measure"}"#).unwrap();
        assert!(older.create_guides && !older.guide_marks);
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = Storage::default();
        for mode in [false, true] {
            app.create_guides = mode;
            app.guide_marks = mode;
            app.chain_settings = benchup_core::ChainSettings { ridge: 0.25, marks: mode, ..Default::default() };
            app.chain_timbers = chain_placing::ChainTimberSettings { brace: [0.12, 0.18], mirror: mode, slope: Some("3:4:5".into()), ..Default::default() };
            app.knekt_settings = benchup_core::KnektSettings { inside: 1.1, ..Default::default() };
            app.lath_settings = lath_editing::LathSettings { pins: mode, show_bend: mode };
            app.square_settings = square_tool::SquareSettings { bevel: true, angle: if mode { "3:4" } else { "no angle" }.into() };
            app.compass_settings = compass_tool::CompassSettings { arc: mode, keep: mode };
            app.compass_radius = Some(0.5);
            app.set_tool(Tool::TapeMeasure);
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.create_guides, mode);
            assert_eq!(restored.guide_marks, mode);
            assert_eq!(restored.tool, Tool::TapeMeasure);
            assert_eq!(restored.chain_settings, app.chain_settings);
            assert_eq!(restored.chain_timbers, app.chain_timbers);
            assert_eq!(restored.lath_settings, app.lath_settings);
            assert_eq!((restored.compass_settings, restored.compass_radius), (app.compass_settings, None));
            // A new session starts square; the bevel keeps its angle when it is one.
            assert!(!restored.square_settings.bevel);
            assert_eq!(restored.square_settings.angle, if mode { "3:4" } else { "45" });
            assert_eq!(restored.knekt_settings, app.knekt_settings);
            restored.replace_project(Document::default(), None, &egui::Context::default());
            assert_eq!(restored.create_guides, mode);
            assert!(restored.doc.model.guides.is_empty());
        }
    }
}

impl Default for ToolPreferences {
    fn default() -> Self {
        Self {
            active: Tool::Select,
            drawing: Tool::Line,
            measurement: Tool::Dimensions,
            solid: Tool::Union,
            advanced: Tool::Scale,
            polygon_sides: 6,
            push_pull_new_faces: false,
            move_copy: false,
            create_guides: true,
            guide_marks: false,
            chain: Default::default(),
            chain_timbers: Default::default(),
            lath: Default::default(),
            bevel_angle: square_tool::SquareSettings::default().angle,
            compass: Default::default(),
            knekts: Default::default(),
            walk_sitting: false,
            axis_lock: None,
            second_axis_lock: None,
        }
    }
}

impl ToolPreferences {
    fn capture(app: &BenchUpApp) -> Self {
        Self {
            active: app.tool_before_materials.map_or(app.tool, |(tool, _)| tool),
            drawing: app.drawing_tool,
            measurement: app.measurement_tool,
            solid: app.solid_tool,
            advanced: app.advanced_tool,
            polygon_sides: app.polygon_sides,
            push_pull_new_faces: app.push_pull_new_faces,
            move_copy: app.move_copy,
            create_guides: app.create_guides,
            guide_marks: app.guide_marks,
            chain: app.chain_settings,
            chain_timbers: app.chain_timbers.clone(),
            lath: app.lath_settings,
            bevel_angle: app.square_settings.angle.clone(),
            compass: app.compass_settings,
            knekts: app.knekt_settings,
            walk_sitting: app.walk.sitting,
            axis_lock: app.lock,
            second_axis_lock: app.second_lock,
        }
    }

    fn restore(&self, app: &mut BenchUpApp) {
        let defaults = Self::default();
        app.drawing_tool = if Tool::DRAWING.contains(&self.drawing) {
            self.drawing
        } else {
            defaults.drawing
        };
        app.measurement_tool = if self.drawing == Tool::Image {
            // Migrate the Image choice saved before it moved below Text.
            Tool::Image
        } else if Tool::MEASUREMENT_MENU.contains(&self.measurement) {
            self.measurement
        } else {
            defaults.measurement
        };
        app.solid_tool = if self.solid.is_solid() {
            self.solid
        } else {
            defaults.solid
        };
        app.advanced_tool = if self.advanced.is_advanced() {
            self.advanced
        } else {
            defaults.advanced
        };
        app.polygon_sides = self.polygon_sides.clamp(3, 64);
        // This resets transient state without executing the tool (solid tools
        // can otherwise act immediately on selected geometry).
        app.set_tool(self.active);
        app.push_pull_new_faces = self.push_pull_new_faces;
        app.move_copy = self.move_copy;
        app.create_guides = self.create_guides;
        app.guide_marks = self.guide_marks;
        app.chain_settings = benchup_core::ChainSettings { ridge: self.chain.ridge.clamp(0., 1.), ..self.chain };
        app.chain_timbers = self.chain_timbers.clone().checked();
        app.lath_settings = self.lath;
        app.square_settings = square_tool::SquareSettings::remembered(&self.bevel_angle);
        app.compass_settings = self.compass;
        app.knekt_settings = if self.knekts.valid() { self.knekts } else { Default::default() };
        app.walk.sitting = self.walk_sitting;
        app.lock = self.axis_lock;
        app.second_lock = self.second_axis_lock
            .filter(|axis| self.axis_lock.is_some_and(|first| first != *axis));
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct SnappingPreferences {
    // Read the former master switch when migrating older saved preferences.
    // New captures store true and express the effective choices in the targets.
    geometry: bool,
    edges: bool,
    faces: bool,
    face_centers: bool,
    measurements: bool,
    // Older preferences tied construction guides to enabled geometry targets.
    guides: Option<bool>,
    axes: bool,
    grid: bool,
    only_visible: bool,
}

impl Default for SnappingPreferences {
    fn default() -> Self {
        Self {
            geometry: true,
            edges: true,
            faces: true,
            face_centers: true,
            measurements: false,
            guides: None,
            axes: true,
            grid: false,
            only_visible: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct CuttingPlanPreferences {
    layout: crate::cutting_layout::Settings,
    selection: Option<bool>,
    used_area_cost: bool,
}

impl Default for CuttingPlanPreferences {
    fn default() -> Self {
        Self {
            layout: Default::default(),
            selection: None,
            used_area_cost: false,
        }
    }
}

// Keep framing (target and distance) in the document, so opening another
// project never inherits the previous model's position or scale.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct CameraPreferences {
    projection: Projection,
    fov: f64,
    yaw: f64,
    pitch: f64,
}

impl Default for CameraPreferences {
    fn default() -> Self {
        Self::capture(&Camera::default())
    }
}

impl CameraPreferences {
    pub(super) fn capture(camera: &Camera) -> Self {
        Self {
            projection: camera.projection,
            fov: camera.fov,
            yaw: camera.yaw,
            pitch: camera.pitch,
        }
    }

    pub(super) fn restore(&self, camera: &mut Camera) {
        let candidate = Camera {
            projection: self.projection,
            fov: self.fov,
            yaw: self.yaw,
            pitch: self.pitch,
            ..camera.clone()
        };
        if candidate.valid() {
            *camera = candidate;
        }
    }
}

#[derive(Clone, Default)]
struct SectionMemory(
    std::collections::BTreeMap<String, bool>,
    std::collections::BTreeMap<String, egui::Id>,
    std::collections::BTreeMap<String, String>,
);

#[derive(Clone, Default)]
struct ScrollMemory {
    positions: std::collections::BTreeMap<String, [f32; 2]>,
    scopes: std::collections::BTreeMap<String, egui::Id>,
}

#[derive(Clone, Default)]
struct ModalSizes(std::collections::BTreeMap<String, [f32; 2]>);

fn modal_sizes_id() -> egui::Id {
    egui::Id::unique((PREFERENCE_KEY, "modal_sizes"))
}

pub(crate) fn modal_size(ctx: &egui::Context, key: &str) -> Option<Vec2> {
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<ModalSizes>(modal_sizes_id())
            .0
            .get(key)
            .copied()
    })
    .filter(|size| size.iter().all(|value| value.is_finite() && *value > 0.))
    .map(|[x, y]| egui::vec2(x, y))
}

pub(crate) fn remember_modal_size(ctx: &egui::Context, key: &str, size: Vec2) {
    if size.is_finite() && size.x > 0. && size.y > 0. {
        ctx.data_mut(|data| {
            data.get_temp_mut_or_default::<ModalSizes>(modal_sizes_id())
                .0
                .insert(key.to_owned(), [size.x, size.y]);
        });
    }
}

fn scroll_memory_id() -> egui::Id {
    egui::Id::unique((PREFERENCE_KEY, "scroll_positions"))
}

fn valid_scroll_position(position: [f32; 2]) -> [f32; 2] {
    position.map(|value| if value.is_finite() { value.max(0.) } else { 0. })
}

// Restore only when entering a new UI scope, so normal wheel input, dragging,
// and kinetic scrolling remain owned by egui. Keys are independent of layout.
pub(super) fn restored_scroll_area(
    ui: &egui::Ui,
    key: &str,
    area: egui::ScrollArea,
) -> egui::ScrollArea {
    let position = ui.ctx().data_mut(|data| {
        let memory = data.get_temp_mut_or_default::<ScrollMemory>(scroll_memory_id());
        let previous_scope = memory.scopes.insert(key.to_owned(), ui.scope_id());
        (previous_scope != Some(ui.scope_id()))
            .then(|| memory.positions.get(key).copied())
            .flatten()
    });
    if let Some(position) = position {
        area.scroll_offset(egui::vec2(position[0], position[1]))
    } else {
        area
    }
}

pub(super) fn remember_scroll(ctx: &egui::Context, key: &str, offset: Vec2) {
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<ScrollMemory>(scroll_memory_id())
            .positions
            .insert(key.to_owned(), valid_scroll_position([offset.x, offset.y]));
    });
}

fn section_memory_id() -> egui::Id {
    egui::Id::unique(PREFERENCE_KEY)
}

// All inspector disclosures (including future ones) use these helpers, with a
// stable key independent of their position, title, and docked/floating layout.
// Editable items keep opaque disclosure keys when their label or position changes.
#[cfg(test)]
pub(super) fn item_section_key(ctx: &egui::Context, alias: &str) -> String {
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<SectionMemory>(section_memory_id())
            .2
            .entry(alias.to_owned())
            .or_insert_with(|| format!("inspector/item/{}", benchup_core::MaterialId::new_v4()))
            .clone()
    })
}

#[cfg(test)]
pub(super) fn rename_item_section(ctx: &egui::Context, from: &str, to: &str) {
    ctx.data_mut(|data| {
        let memory = data.get_temp_mut_or_default::<SectionMemory>(section_memory_id());
        if let Some(key) = memory.2.remove(from) {
            memory.2.insert(to.to_owned(), key);
        }
    });
}

pub(super) fn remembered_section_open(ctx: &egui::Context, key: &str) -> Option<bool> {
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<SectionMemory>(section_memory_id())
            .0
            .get(key)
            .copied()
    })
}

pub(super) fn restore_section(ctx: &egui::Context, id: egui::Id, key: &str, default_open: bool) {
    let open = remembered_section_open(ctx, key);
    let mut state =
        egui::collapsing_header::CollapsingState::load_with_default_open(ctx, id, default_open);
    if let Some(open) = open {
        state.set_open(open);
    }
    state.store(ctx);
}

// CollapsingHeader owns its internal UI scope. Force the remembered value only
// when entering a different scope, then let egui handle clicks normally.
pub(super) fn restored_header_open(ui: &egui::Ui, key: &str, default_open: bool) -> Option<bool> {
    ui.ctx().data_mut(|data| {
        let memory = data.get_temp_mut_or_default::<SectionMemory>(section_memory_id());
        let previous_scope = memory.1.insert(key.to_owned(), ui.scope_id());
        (previous_scope != Some(ui.scope_id()))
            .then(|| memory.0.get(key).copied().unwrap_or(default_open))
    })
}

pub(super) fn remember_section(ctx: &egui::Context, id: egui::Id, key: &str) {
    if let Some(state) = egui::collapsing_header::CollapsingState::load(ctx, id) {
        ctx.data_mut(|data| {
            data.get_temp_mut_or_default::<SectionMemory>(section_memory_id())
                .0
                .insert(key.to_owned(), state.is_open());
        });
    }
}

pub(super) fn set_section_open(ctx: &egui::Context, key: &str, open: bool) {
    ctx.data_mut(|data| {
        let memory = data.get_temp_mut_or_default::<SectionMemory>(section_memory_id());
        memory.0.insert(key.to_owned(), open);
        // Apply the new value even to a CollapsingHeader already in this scope.
        memory.1.remove(key);
    });
}

pub(super) fn matches_part(name: &str, id: Option<u64>, query: &str) -> bool {
    query.is_empty() || name.to_lowercase().contains(query)
        || id.is_some_and(|id| format!("#{id}").contains(query))
}

impl BenchUpApp {
    pub(super) fn request_outliner_search(&mut self, ctx: &egui::Context) {
        let (key, search_id) = match self.main_section {
            MainSection::Joinery => (joinery_stage::JoinerySection::Joints.key(), "joinery_stage/search"),
            MainSection::Shaping => (
                shaping_stage::ShapingSection::Routes.key(),
                shaping_stage::ROUTES_SEARCH_ID,
            ),
            MainSection::CutList => (cut_list_stage::CutListSection::Parts.key(), OUTLINER_SEARCH_ID),
            MainSection::Cnc => (cnc_stage::Section::Parts.key(), OUTLINER_SEARCH_ID),
            MainSection::Assembly => (assembly_stage::Section::Parts.key(), OUTLINER_SEARCH_ID),
            MainSection::Plan => (plan_stage::Section::Steps.key(), plan_stage::SEARCH_ID),
            MainSection::Drawings => (drawings::Section::Sheets.key(), drawings::SEARCH_ID),
            MainSection::Estimate => return,
            _ => (InspectorSection::Outliner.key(), OUTLINER_SEARCH_ID),
        };
        self.inspector = true;
        self.focus_outliner_search = search_id == OUTLINER_SEARCH_ID;
        set_section_open(ctx, key, true);
        ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique(search_id)));
        ctx.request_repaint();
    }

    pub(super) fn restore_startup_preferences(
        &mut self,
        ctx: &egui::Context,
        storage: Option<&dyn eframe::Storage>,
        no_saved_document: bool,
    ) {
        let first_launch = no_saved_document
            && storage
                .and_then(|storage| crate::identity::preference_string(storage, PREFERENCE_KEY))
                .is_none();
        self.restore_inspector_preferences(ctx, storage);
        self.general_settings.stock.initialize_wood_stock();
        if first_launch {
            self.project.start_open = true;
            // The installed version is the baseline for future update notices.
            self.release_notes.last_seen_version = Some(self.release_notes.latest_version().into());
        } else {
            self.release_notes.open_if_unread();
        }
    }

    pub(super) fn restore_inspector_preferences(
        &mut self,
        ctx: &egui::Context,
        storage: Option<&dyn eframe::Storage>,
    ) {
        self.restore_inspector_preferences_with_language(ctx, storage, settings::detected_language);
    }

    pub(super) fn restore_inspector_preferences_with_language(
        &mut self,
        ctx: &egui::Context,
        storage: Option<&dyn eframe::Storage>,
        detect_language: impl FnOnce() -> &'static str,
    ) {
        self.inspector_order = restore_order(storage);
        let saved_preferences = storage
            .and_then(|storage| crate::identity::preference_value::<InspectorPreferences>(storage, PREFERENCE_KEY));
        let first_launch = saved_preferences.is_none();
        let mut preferences = saved_preferences.unwrap_or_default();
        self.inspector_layout = InspectorLayout::restore(
            preferences.docking.as_ref(),
            preferences.left_docking.as_ref(),
            &self.inspector_order,
        );
        self.inspector_order = self.inspector_layout.order();
        self.drawings.preferences = preferences.drawings.clone();
        self.drawings.preferences.restore_method();
        self.drawings_sidebar = SidebarLayout::restore_stage(&preferences.drawings_sidebar);
        // Migrate only the previous default stack. A later manual reorder,
        // including a return to the old order, must survive the next reload.
        if preferences.drawings_sidebar_version == 0 {
            use drawings::Section::{Annotations, Set, TitleBlock, Tolerances, Views};
            if let Some(docking::DockLayout::Stack { sections, .. }) = &mut self.drawings_sidebar.dock
                && sections.as_slice() == [Views, Set, TitleBlock, Annotations, Tolerances]
            {
                sections.swap(3, 4);
            }
        }
        self.plan_sidebar = SidebarLayout::restore_stage(&preferences.plan_sidebar);
        self.plan_options = preferences.plan_options.clone();
        self.assembly_sidebar = SidebarLayout::restore_stage(&preferences.assembly_sidebar);
        self.assembly.options = preferences.assembly_options.clone();
        self.cnc_sidebar = SidebarLayout::restore_stage(&preferences.cnc_sidebar);
        // Older stacks may have appended Sheet layout below the part details.
        // Leave custom splits and subsequent manual reordering alone.
        if preferences.cnc_sidebar_version == 0
            && let Some(docking::DockLayout::Stack { sections, .. }) = &mut self.cnc_sidebar.dock
        {
            use cnc_stage::Section::{Batch, Frame, Operations};
            if sections.contains(&Batch) && sections.contains(&Operations) && sections.contains(&Frame) {
                let mut order = [Batch, Operations, Frame].into_iter();
                for section in sections.iter_mut().filter(|s| matches!(s, Batch | Operations | Frame)) {
                    *section = order.next().unwrap();
                }
            }
        }
        self.cnc_angles = preferences.cnc_angles;
        self.cnc_selection = preferences.cnc_selection;
        self.cnc_options = preferences.cnc_options.clone();
        self.cut_list_sidebar = SidebarLayout::restore_stage(&preferences.cut_list_sidebar);
        self.estimate_sidebar = SidebarLayout::restore_stage(&preferences.estimate_sidebar);
        self.joinery_sidebar = SidebarLayout::restore_stage(&preferences.joinery_sidebar);
        self.checks.options = preferences.checks.clone();
        self.checks_sidebar = SidebarLayout::restore_stage(&preferences.checks_sidebar);
        self.shaping_sidebar = SidebarLayout::restore_stage(&preferences.shaping_sidebar);
        for position in preferences.scroll_positions.values_mut() {
            *position = valid_scroll_position(*position);
        }
        self.sharing.preferences = preferences.sharing.clone();
        self.account.open = preferences.account_open;
        self.account.menu_open = preferences.account_menu_open;
        self.display_menu_open = preferences.display_menu_open;
        self.display_menu_tab = preferences.display_menu_tab;
        self.units_menu_open = preferences.units_menu_open;
        self.grid_menu_open = preferences.grid_menu_open;
        self.variables_menu_open = preferences.variables_menu_open;
        self.constraint_variables_tab = preferences.constraint_variables_tab;
        self.constraint_source_mode = preferences.constraint_source_mode;
        self.constraint_reference_mode = preferences.constraint_reference_mode;
        self.constraint_geometry_reference_mode = preferences.constraint_geometry_reference_mode;
        self.constraint_sheet_position = preferences.constraint_sheet_position
            .filter(|position| position.iter().all(|v| (0.0..=1.0).contains(v)));
        self.tags_menu_open = preferences.tags_menu_open;
        self.component_library_open = preferences.component_library_open;
        self.general_settings = preferences.general.clone();
        self.agent_link.setup_tab = preferences.agent_setup_tab;
        self.main_section = match preferences.main_section {
            MainSection::Plan => MainSection::Design,
            section => section,
        };
        self.deferred_section = None;
        if first_launch {
            self.general_settings.language = detect_language().into();
        }
        self.general_settings.normalize();
        benchup_core::i18n::set_language(&self.general_settings.language);
        self.tool_before_materials = None;
        preferences.tools.restore(self);
        self.sketch_stock_id = preferences.sketch_stock_id;
        self.sketch_stock_lock_overrides = preferences.sketch_stock_lock_overrides.clone();
        self.orbit_origin = preferences.orbit_origin;
        if preferences.tool_rail_order_revision >= 5
            && tool_rail::valid_layout(&preferences.tool_rail_order, &preferences.rail_groups)
        {
            self.tool_rail_order = preferences.tool_rail_order.clone();
            self.rail_groups = preferences.rail_groups.clone();
            self.tool_rail_separators = preferences.tool_rail_separators.clone().unwrap_or_default();
            self.tool_rail_separators.retain(|&slot| slot <= self.tool_rail_order.len());
            self.tool_rail_separators.sort_unstable();
            self.tool_rail_separators.dedup();
        } else {
            self.rail_groups = tool_rail::default_groups(self.drawing_tool, self.advanced_tool);
            let mut order = preferences.tool_rail_order.clone();
            let mut separators = preferences.tool_rail_separators.clone();
            // Give Measure its own slot beside Dimensions in older layouts.
            if !order.contains(&Tool::TapeMeasure)
                && let Some(index) = order.iter().position(|&tool| tool == Tool::Dimensions)
            {
                order.insert(index, Tool::TapeMeasure);
                if let Some(boundaries) = &mut separators {
                    for boundary in boundaries {
                        if *boundary > index {
                            *boundary = boundary.saturating_add(1);
                        }
                    }
                }
            }
            self.tool_rail_order = normalized_tool_rail_order(&order);
            // Removing standalone slots shifts each saved boundary past them.
            let removed_slots: Vec<_> = order
                .iter()
                .enumerate()
                .filter_map(|(index, tool)| {
                    (!Tool::RAIL.contains(tool) || order[..index].contains(tool)).then_some(index)
                })
                .collect();
            self.tool_rail_separators = match &separators {
                Some(saved) => saved
                    .iter()
                    .copied()
                    .map(|slot| slot - removed_slots.iter().filter(|&&index| index < slot).count())
                    .filter(|&slot| slot <= self.tool_rail_order.len())
                    .collect(),
                None => tool_rail::DEFAULT_SEPARATORS.to_vec(),
            };
            // Apply the new group boundaries once to existing personalized rails.
            if preferences.tool_rail_order_revision == 3 {
                self.tool_rail_separators.extend(self.tool_rail_order.iter().enumerate()
                    .filter_map(|(i, tool)| matches!(tool, Tool::PushPull | Tool::TapeMeasure).then_some(i)));
            }
            self.tool_rail_separators.sort_unstable();
            self.tool_rail_separators.dedup();
            // Keep the Advanced slot at the end of layouts saved before it was added.
            if preferences.tool_rail_order_revision < 2 {
                self.tool_rail_order.retain(|tool| *tool != Tool::Scale);
                self.tool_rail_order.push(Tool::Scale);
            }
        }
        // Restore the launcher only over an empty recovery document.
        if preferences.project_start_open && self.doc.model == Model::default()
            && self.doc.shared_project.is_none() && !self.storage_recovery {
            self.project.start_open = true;
            self.project.modified = false;
        }
        self.project.start_units_chosen = preferences.start_units_chosen;
        self.project.recent = preferences.recent_projects.clone();
        self.project.recent.truncate(10);
        self.project.import_format =
            if ["skp", "stl", "obj", "dxf"].contains(&preferences.import_format.as_str()) {
                preferences.import_format.clone()
            } else {
                "skp".into()
            };
        self.joinery = preferences.joinery.clone();
        self.joinery.sanitize();
        self.router = preferences.router.clone();
        // Tool restoration must honor the saved Selection/Router disclosures.
        self.router_editor.active = false;
        self.router_editor.reveal = false;
        self.router.sanitize();
        self.fasteners = preferences.fasteners.clone();
        self.fasteners.sanitize();
        self.project.export_stl = preferences.export_stl;
        self.project.face_svg_separate = preferences.face_svg_separate;
        self.time_estimates = preferences.time_estimates.clone();
        self.time_estimates.sanitize();
        self.joinery_rates = preferences.joinery_rates.clone();
        self.joinery_rates.sanitize();
        self.router_rates = preferences.router_rates;
        self.estimate_pricing = preferences.estimate_pricing;
        self.estimate_pricing.sanitize();
        self.estimate_operation_allowances = preferences.estimate_operation_allowances.clone();
        self.estimate_operation_allowances.sanitize();
        self.estimate_category = preferences.estimate_category;
        self.quote_options = preferences.quote_options;
        self.estimate_quote = preferences.estimate_quote;
        self.router_rates.sanitize();
        self.finish_product_filters = preferences.finish_product_filters.clone();
        self.stock_material_filter = preferences.stock_material_filter.clone();
        self.material_brush = preferences.material_brush;
        self.material_tool = preferences.material_tool;
        self.material_grain = preferences.material_grain;
        self.material_tool_filter = preferences.material_tool_filter.clone();
        self.material_stock_filter = preferences.material_stock_filter.clone();
        self.wood_type_filters = preferences.wood_type_filters.clone();
        self.inspector = preferences.visible;
        let restore_width = |width: f32| {
            if width.is_finite() {
                width.clamp(MIN_INSPECTOR_WIDTH, MAX_INSPECTOR_WIDTH)
            } else {
                300.
            }
        };
        self.inspector_width = restore_width(preferences.width);
        self.left_inspector_width = restore_width(preferences.left_width);
        self.component_filter = preferences.component_filter.clone();
        self.outliner_filter = preferences.outliner_filter.clone();
        self.shaping_filter = preferences.shaping_filter.clone();
        self.sharp_edges_filter = preferences.sharp_edges_filter.clone();
        self.parts_grouping = preferences.parts_grouping.unwrap_or_else(|| {
            let material = preferences.parts_by_material.unwrap_or_else(|| {
                preferences.display.as_ref().is_some_and(|display| display.face_style == FaceStyle::Materials)
            });
            if material { PartsGrouping::Materials } else { PartsGrouping::Shape }
        });
        self.shortcut_filter = preferences.shortcut_filter.clone();
        self.images.preferences = preferences.image.clone();
        self.images.preferences.sanitize();
        self.paint_color = preferences.paint_color;
        self.paint_target = preferences.paint_target;
        self.screenshot.settings = preferences.screenshot.clone();
        self.project.cutting_plan_layout = if preferences.cutting_plan.layout.validate().is_ok() {
            preferences.cutting_plan.layout
        } else {
            Default::default()
        };
        self.project.cutting_plan_selection_preference = preferences.cutting_plan.selection;
        self.project.cutting_plan_used_area_cost = preferences.cutting_plan.used_area_cost;
        if let Some(snapping) = &preferences.snapping {
            self.snap_to_measurements = snapping.measurements;
            self.snap_to_edge = snapping.geometry && snapping.edges;
            self.snap_to_face = snapping.geometry && snapping.faces;
            self.snap_to_face_center = snapping.geometry && snapping.face_centers;
            self.doc.snap_to_axes = snapping.axes;
        }
        self.sync_geometry_snapping();
        self.snap_to_guide = preferences.snapping.as_ref()
            .and_then(|snapping| snapping.guides)
            .unwrap_or(self.doc.snap_to_geometry);
        self.snap_to_grid = preferences
            .snapping
            .as_ref()
            .is_some_and(|snapping| snapping.grid);
        self.snap_only_visible = preferences
            .snapping
            .as_ref()
            .is_some_and(|snapping| snapping.only_visible);
        self.release_notes.last_seen_version = preferences.last_seen_release_notes.clone();
        if let Some(display) = &preferences.display
            && display.valid()
        {
            self.doc.display = display.clone();
        }
        if let Some(camera) = &preferences.camera {
            camera.restore(&mut self.doc.camera);
        }
        // Legacy preferences provide defaults. A saved project view takes
        // precedence, including the orientation and projection.
        self.restore_initial_section_selection();
        if self.doc.display.face_style == FaceStyle::Materials {
            self.sync_material_tools();
            self.lock = preferences.tools.axis_lock;
            self.second_lock = preferences.tools.second_axis_lock
                .filter(|axis| self.lock.is_some_and(|first| first != *axis));
        }
        if self.main_section == MainSection::Joinery {
            self.resume_joinery_view(ctx);
        }
        if self.tool == Tool::Walk {
            self.walk.original_camera = Some(self.doc.camera.clone());
        }
        ctx.data_mut(|data| {
            data.insert_temp(
                modal_sizes_id(),
                ModalSizes(preferences.modal_sizes.clone()),
            );
            data.insert_temp(
                scroll_memory_id(),
                ScrollMemory {
                    positions: preferences.scroll_positions.clone(),
                    scopes: Default::default(),
                },
            );
            data.insert_temp(
                section_memory_id(),
                SectionMemory(
                    preferences.sections.clone(),
                    Default::default(),
                    preferences.section_aliases.clone(),
                ),
            )
        });
        self.inspector_preferences = preferences;
        self.sync_stock_materials(ctx);
    }

    fn current_inspector_preferences(&self, ctx: &egui::Context) -> InspectorPreferences {
        // A joint close-up or Shaping preview must not become a global default.
        let design = self.design_view_defaults();
        let mut display = self.doc.display.clone();
        if let Some(view) = design {
            view.restore_display(&mut display);
        }
        // Capture the default docks even before the inspector first renders.
        let initial_layout;
        let layout = if self.inspector_layout.left_dock.is_some() {
            &self.inspector_layout
        } else {
            initial_layout = InspectorLayout::restore(
                self.inspector_layout.dock.as_ref(),
                None,
                &self.inspector_order,
            );
            &initial_layout
        };
        InspectorPreferences {
            joinery: self.joinery.clone(),
            router: self.router.clone(),
            fasteners: self.fasteners.clone(),
            sharing: self.sharing.preferences.clone(),
            account_open: self.account.open,
            account_menu_open: self.account.menu_open,
            display_menu_open: self.display_menu_open,
            display_menu_tab: self.display_menu_tab,
            units_menu_open: self.units_menu_open,
            grid_menu_open: self.grid_menu_open,
            variables_menu_open: self.variables_menu_open,
            constraint_variables_tab: self.constraint_variables_tab,
            constraint_source_mode: self.constraint_source_mode,
            constraint_reference_mode: self.constraint_reference_mode,
            constraint_geometry_reference_mode: self.constraint_geometry_reference_mode,
            constraint_sheet_position: self.constraint_sheet_position,
            tags_menu_open: self.tags_menu_open,
            component_library_open: self.component_library_open,
            general: self.general_settings.clone(),
            visible: self.inspector,
            width: self.inspector_width,
            docking: layout.dock.clone(),
            left_width: self.left_inspector_width,
            left_docking: layout.left_dock.clone(),
            drawings: self.drawings.preferences.clone(),
            drawings_sidebar: self.drawings_sidebar.saved(),
            drawings_sidebar_version: 1,
            plan_sidebar: self.plan_sidebar.saved(),
            plan_options: self.plan_options.clone(),
            assembly_sidebar: self.assembly_sidebar.saved(),
            assembly_options: self.assembly.options.clone(),
            cnc_sidebar: self.cnc_sidebar.saved(),
            cnc_sidebar_version: 1,
            cnc_angles: self.cnc_angles,
            cnc_selection: self.cnc_selection,
            cnc_options: self.cnc_options.clone(),
            cut_list_sidebar: self.cut_list_sidebar.saved(),
            estimate_sidebar: self.estimate_sidebar.saved(),
            joinery_sidebar: self.joinery_sidebar.saved(),
            checks: self.checks.options.clone(),
            checks_sidebar: self.checks_sidebar.saved(),
            shaping_sidebar: self.shaping_sidebar.saved(),
            component_filter: self.component_filter.clone(),
            outliner_filter: self.outliner_filter.clone(),
            shaping_filter: self.shaping_filter.clone(),
            sharp_edges_filter: self.sharp_edges_filter.clone(),
            parts_grouping: Some(self.parts_grouping),
            parts_by_material: None,
            shortcut_filter: self.shortcut_filter.clone(),
            image: self.images.preferences.clone(),
            paint_color: self.paint_color,
            paint_target: self.tool_before_materials.map_or(self.paint_target, |(_, target)| target),
            tools: ToolPreferences::capture(self),
            orbit_origin: design.map_or(self.orbit_origin, |view| view.orbit_origin),
            tool_rail_order: self.tool_rail_order.clone(),
            tool_rail_order_revision: 5,
            rail_groups: self.rail_groups.clone(),
            tool_rail_separators: Some(self.tool_rail_separators.clone()),
            snapping: Some(SnappingPreferences {
                geometry: true,
                edges: self.doc.snap_to_geometry && self.snap_to_edge,
                faces: self.doc.snap_to_geometry && self.snap_to_face,
                face_centers: self.doc.snap_to_geometry && self.snap_to_face_center,
                measurements: self.snap_to_measurements,
                guides: Some(self.snap_to_guide),
                axes: self.doc.snap_to_axes,
                grid: self.snap_to_grid,
                only_visible: self.snap_only_visible,
            }),
            cutting_plan: CuttingPlanPreferences {
                layout: self.project.cutting_plan_layout,
                selection: self.project.cutting_plan_selection_preference,
                used_area_cost: self.project.cutting_plan_used_area_cost,
            },
            time_estimates: self.time_estimates.clone(),
            joinery_rates: self.joinery_rates.clone(),
            router_rates: self.router_rates,
            estimate_pricing: self.estimate_pricing,
            estimate_operation_allowances: self.estimate_operation_allowances.clone(),
            estimate_category: self.estimate_category,
            quote_options: self.quote_options,
            estimate_quote: self.estimate_quote,
            finish_product_filters: self.finish_product_filters.clone(),
            stock_material_filter: self.stock_material_filter.clone(),
            material_brush: self.material_brush,
            material_tool: self.material_tool,
            material_grain: self.material_grain,
            material_tool_filter: self.material_tool_filter.clone(),
            material_stock_filter: self.material_stock_filter.clone(),
            sketch_stock_id: self.sketch_stock_id,
            sketch_stock_lock_overrides: self.sketch_stock_lock_overrides.clone(),
            wood_type_filters: self.wood_type_filters.clone(),
            last_seen_release_notes: self.release_notes.last_seen_version.clone(),
            display: Some(display),
            camera: Some(CameraPreferences::capture(design.map_or(&self.doc.camera, |view| &view.camera))),
            screenshot: self.screenshot.settings.clone(),
            project_start_open: self.project.start_open,
            start_units_chosen: self.project.start_units_chosen,
            recent_projects: self.project.recent.clone(),
            import_format: self.project.import_format.clone(),
            export_stl: self.project.export_stl,
            face_svg_separate: self.project.face_svg_separate,
            section_aliases: ctx.data_mut(|data| {
                data.get_temp_mut_or_default::<SectionMemory>(section_memory_id())
                    .2
                    .clone()
            }),
            sections: ctx.data_mut(|data| {
                data.get_temp_mut_or_default::<SectionMemory>(section_memory_id())
                    .0
                    .clone()
            }),
            modal_sizes: ctx.data_mut(|data| {
                data.get_temp_mut_or_default::<ModalSizes>(modal_sizes_id())
                    .0
                    .clone()
            }),
            scroll_positions: ctx.data_mut(|data| {
                data.get_temp_mut_or_default::<ScrollMemory>(scroll_memory_id())
                    .positions
                    .clone()
            }),
            agent_setup_tab: self.agent_link.setup_tab,
            main_section: self.deferred_section.unwrap_or(self.main_section),
        }
    }

    pub(super) fn save_inspector_preferences(&self, storage: &mut dyn eframe::Storage) {
        // Preserve unreadable settings before saving defaults over them. A
        // future migration failure must not destroy the user's catalogs.
        if let Some(raw) = storage.get_string(PREFERENCE_KEY)
            && crate::identity::preference_value::<InspectorPreferences>(storage, PREFERENCE_KEY).is_none()
        {
            storage.set_string("benchup.inspector.unreadable-backup.v1", raw);
        }
        eframe::set_value(storage, PREFERENCE_KEY, &self.inspector_preferences);
        // The browser loading screen needs the selected language before WASM
        // can deserialize InspectorPreferences. Keep this derived mirror in
        // the same immediate-save path as the authoritative preferences.
        storage.set_string(
            "benchup.startup-language.v1",
            self.inspector_preferences.general.language.clone(),
        );
        save_order(&self.inspector_order, storage);
    }

    pub(super) fn persist_inspector_changes<'storage>(
        &mut self,
        ctx: &egui::Context,
        storage: Option<&mut (dyn eframe::Storage + 'storage)>,
        order_changed: bool,
    ) {
        let preferences = self.current_inspector_preferences(ctx);
        let resume_autosave =
            preferences.general.autosave && !self.inspector_preferences.general.autosave;
        let mut before = std::mem::replace(&mut self.inspector_preferences, preferences);
        // Turning the view changes these every frame. They wait for the next
        // regular save, so an orbit does not rewrite the whole settings file.
        if let (Some(old), Some(new)) = (&mut before.camera, &self.inspector_preferences.camera) {
            (old.yaw, old.pitch) = (new.yaw, new.pitch);
        }
        let changed = before != self.inspector_preferences;
        if (changed || order_changed)
            && let Some(storage) = storage
        {
            self.save_inspector_preferences(storage);
        }
        // The token-bound selection overlay also carries section views. A
        // camera-only change needn't serialize the geometry on every frame.
        let selection_changed = self.sync_selection();
        // Coalesce continuous navigation until the gesture ends. Section
        // switches, explicit saves and shutdown always capture immediately.
        let moving = self.navigating()
            || self.space_mouse.pivot.is_some()
            || (self.tool == Tool::Walk
                && self.general_settings.autosave
                && self.dirty_since.is_some());
        let view_changed = (selection_changed || !moving) && self.sync_section_view();
        if !self.general_settings.autosave {
            return;
        }
        if (resume_autosave && !self.storage_recovery)
            || (selection_changed && (self.dirty_since.is_some() || self.storage_recovery))
        {
            self.persist();
        } else if selection_changed || view_changed {
            self.save_error = storage::save_selection(&self.doc).err();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum InspectorSection {
    Outliner,
    EntityInfo,
    TimeCostEstimates,
    Materials,
    History,
    Router,
    Joints,
    MaterialEstimate,
    ParametricEdges,
    // Legacy serialized sections retained only to migrate saved layouts.
    Components,
    Units,
    Tags,
    Display,
    View,
    Fasteners,
    Appearance,
}

#[derive(Clone, Copy, Default)]
pub(super) struct SectionVisibility {

    show_router: bool,
}

pub(super) fn restore_order(
    storage: Option<&dyn eframe::Storage>,
) -> [InspectorSection; InspectorSection::COUNT] {
    let Some(saved) = storage.and_then(|storage| {
        crate::identity::preference_value::<Vec<InspectorSection>>(storage, ORDER_PREFERENCE_KEY)
            // The original preference used a fixed five-element RON tuple.
            .or_else(|| {
                crate::identity::preference_value::<[InspectorSection; 5]>(storage, ORDER_PREFERENCE_KEY)
                    .map(Vec::from)
            })
    }) else {
        return InspectorSection::ALL;
    };
    let mut order = Vec::new();
    for section in saved {
        if InspectorSection::LEGACY.contains(&section) {
            continue;
        }
        if order.contains(&section) {
            return InspectorSection::ALL;
        }
        order.push(section);
    }
    // Keep the saved sequence and append missing sections in default order.
    for section in InspectorSection::ALL {
        if !order.contains(&section) {
            order.push(section);
        }
    }
    order.try_into().unwrap_or(InspectorSection::ALL)
}

pub(super) fn save_order(
    order: &[InspectorSection; InspectorSection::COUNT],
    storage: &mut dyn eframe::Storage,
) {
    eframe::set_value(storage, ORDER_PREFERENCE_KEY, &order.to_vec());
    storage.flush();
}

#[cfg(test)]
mod preference_tests {
    use super::*;

    #[test]
    fn retired_fastener_section_is_removed_without_resetting_saved_order() {
        let mut storage=SavedPreferences::default();
        let mut old=InspectorSection::ALL.to_vec();old.insert(2,InspectorSection::Fasteners);
        eframe::set_value(&mut storage,ORDER_PREFERENCE_KEY,&old);
        assert_eq!(restore_order(Some(&storage)),InspectorSection::ALL);
    }

    #[test]
    fn shaping_library_persists_before_a_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut profile = benchup_core::router::Settings::matched_bit(benchup_core::router::Pattern::Ogee);
        let bit = std::sync::Arc::make_mut(profile.bit.as_mut().unwrap());
        bit.name = "Shop set".into();
        bit.cope = true;
        bit.clearance = 0.00015;
        app.router.library = serde_json::from_value(serde_json::json!({
            "saved": [profile], "current":{"Personal":0}, "filter":2,
            "view":1, "angles":[0.44,-0.7], "gap":0.4, "tool":2, "snap":false
        })).unwrap();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.router.library, app.router.library);
        assert_ne!(restored.router.library, router::Preferences::default().library);
        assert!(restored.doc.model.routes.is_empty());
        assert!(!app.project.modified);
    }

    #[test]
    fn router_preferences_save_without_model_edits_and_default_for_older_projects() {
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(old.router, router::Preferences::default());
        let legacy: InspectorPreferences =
            serde_json::from_str(r#"{"router":{"shaping_orbit":true}}"#).unwrap();
        assert!(legacy.router.shaping_orbit);
        assert!(!legacy.router.shaping_clean);
        let old_display: DisplaySettings = serde_json::from_str("{}").unwrap();
        assert!(old_display.router_preview);
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut model = Model::default();
        let edge = model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let mut app = BenchUpApp::with_document(Document { model, ..Default::default() }, None, true);
        app.selected.insert(edge);
        app.set_tool(Tool::Router);
        app.router.brush=true;
        app.router.settings = benchup_core::router::Settings {
            profile: benchup_core::router::Profile::Chamfer,
            bit: None,
            width: 0.008,
            depth: 0.004,
            offset: 0.003,
            angle_degrees: 26.,
            reverse: true,
        };
        // Select the new profile card through the UI, then save immediately
        // without any model edit or framework autosave.
        use crate::test_ui::ContextExt as _;
        app.reveal_router_section(&ctx);
        let input = |events| egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(640., 1200.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run_test_ui(input(vec![]), |ui| app.router_contents(ui));
        let output = ctx.run_test_ui(input(vec![]), |ui| app.router_contents(ui));
        fn find_text(shape: &egui::Shape, label: &str) -> Option<Pos2> {
            match shape {
                egui::Shape::Text(text) if text.galley.job.text == label => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| find_text(shape, label)),
                _ => None,
            }
        }
        for retired in [
            "Close Router",
            "Apply routing",
            "Live preview",
            "Use selected edges",
        ] {
            assert!(
                output
                    .shapes
                    .iter()
                    .all(|shape| find_text(&shape.shape, retired).is_none())
            );
        }
        let pos = output
            .shapes
            .iter()
            .find_map(|shape| find_text(&shape.shape, benchup_core::router::Profile::None.label()))
            .expect("None profile card");
        for pressed in [true, false] {
            let _ = ctx.run_test_ui(
                input(vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]),
                |ui| app.router_contents(ui),
            );
        }
        assert!(app.router.brush);
        assert_eq!(
            app.router.settings.profile,
            benchup_core::router::Profile::None
        );
        app.doc.display.router_preview = false;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.router, app.router);
        assert_eq!(restored.tool, Tool::Router);
        assert!(!restored.doc.display.router_preview);
        assert!(restored.doc.model.routes.is_empty());
        assert!(!restored.project.modified);
    }

    #[test]
    fn router_first_launch_is_hidden_with_none_selected() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&ctx, None);
        assert_eq!(
            app.router.settings.profile,
            benchup_core::router::Profile::None
        );
        let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
            app.inspector_contents(ui, InspectorSide::Right);
        });
        assert!(!app.current_inspector_preferences(&ctx).sections.contains_key("router"));
        assert!(app.doc.model.routes.is_empty());
        assert!(!app.project.modified);
    }

    #[test]
    fn independent_inspector_disclosures_restore_without_model_edits_or_reopening_on_startup() {
        let legacy: InspectorPreferences = serde_json::from_str(r#"{"router":{"open":true}}"#).unwrap();
        assert_eq!(legacy.router, router::Preferences::default());
        for (properties_open, router_open) in [(true, false), (true, true), (false, false), (false, true)] {
            let ctx = egui::Context::default();
            let mut storage = SavedPreferences::default();
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.set_tool(Tool::Router);
            app.reveal_router_section(&ctx);
            set_section_open(&ctx, "entity_info", properties_open);
            set_section_open(&ctx, "router", router_open);
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                app.begin_inspector_layout(ui);
                app.inspector_contents(ui, InspectorSide::Right);
            });
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(!app.project.modified);
            assert!(app.doc.history.is_empty());
            let restored_ctx = egui::Context::default();
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
            // Rendering the normal inspector cannot force saved disclosures open.
            restored.reveal_router_section(&restored_ctx);
            let preferences = restored.current_inspector_preferences(&restored_ctx);
            assert_eq!(preferences.sections["entity_info"], properties_open);
            assert_eq!(preferences.sections["router"], router_open);
            assert_eq!(restored.tool, Tool::Router);
            assert!(!restored.project.modified);
        }
    }

    #[test]
    fn joinery_preferences_save_without_model_edit_and_restore_legacy_defaults() {
        let defaults: InspectorPreferences=serde_json::from_str("{}").unwrap();
        assert_eq!(defaults.joinery,joinery::Preferences::default());
        // Saved inspector data from the retired standalone editor may still include `open`.
        let legacy: InspectorPreferences = serde_json::from_str(
            r#"{"joinery":{"open":true,"reverse":true,"search":"rail"}}"#,
        ).unwrap();
        assert!(legacy.joinery.reverse);
        assert_eq!(legacy.joinery.search, "rail");
        assert_eq!(legacy.main_section, MainSection::Design);
        assert_eq!(defaults.joinery.settings.dovetail_pin_width, 0.005);
        assert_eq!(defaults.joinery.settings.pocket_width, 0.03);
        assert_eq!(defaults.joinery.settings.pocket_thickness, 0.004);
        assert_eq!(defaults.joinery.settings.pocket_depth, 0.01);
        assert_eq!(defaults.joinery.settings.pocket_count, 1);
        assert_eq!(defaults.joinery.settings.screw_length, 0.05);
        assert_eq!(defaults.joinery.settings.screw_head, 0.008);
        assert_eq!(defaults.joinery.settings.screw_end_distance, 0.04);
        assert_eq!(defaults.joinery.settings.trim, benchup_core::joinery::TrimBoard::None);
        assert_eq!(defaults.joinery.settings.trim_axis, None);
        assert_eq!(defaults.joinery.settings.keep_end, benchup_core::joinery::KeepEnd::Lower);
        let display:DisplaySettings=serde_json::from_str("{}").unwrap();
        assert!(!display.joinery_exploded);
        let ctx=egui::Context::default();
        let mut storage=SavedPreferences::default();
        let mut app=BenchUpApp::with_document(Document::default(),None,true);
        assert!(defaults.joinery.search.is_empty());
        app.joinery.search = "apron".into();
        app.joinery.contacts_search = "seat".into();
        app.joinery.selected_joints_search = "rail".into();
        app.joinery.apply_matching = true;
        app.joinery.orbit = true;
        app.joinery.settings.kind=benchup_core::joinery::JointKind::Domino;
        app.joinery.settings.pocket_width=0.05;
        app.joinery.settings.pocket_thickness=0.008;
        app.joinery.settings.pocket_depth=0.025;
        app.joinery.settings.pocket_count=3;
        app.joinery.settings.depth_axis=2;
        app.joinery.settings.width_axis=0;
        app.joinery.settings.width_ratio=0.6;
        app.joinery.settings.height_ratio=0.7;
        app.joinery.settings.fingers=6;
        app.joinery.settings.dovetails=3;
        app.joinery.settings.dovetail_width=Some(0.02);
        app.joinery.settings.dovetail_length=Some(0.035);
        app.joinery.settings.dovetail_pin_width=0.003;
        app.joinery.settings.clearance=0.0002;
        app.joinery.settings.taper_degrees=12.;
        app.joinery.settings.trim=benchup_core::joinery::TrimBoard::Second;
        app.joinery.settings.trim_axis=Some(1);
        app.joinery.settings.keep_end=benchup_core::joinery::KeepEnd::Upper;
        app.joinery.reverse=true;
        app.doc.display.joinery_exploded=true;
        app.joinery.settings.pegged=true;
        app.joinery.settings.haunched=true;
        app.joinery.settings.mitred=true;
        app.joinery.settings.tenon_length=Some(0.03);
        app.joinery.settings.shoulder_balance=0.3;
        app.joinery.settings.mortise_extra_depth=0.002;
        app.persist_inspector_changes(&ctx,Some(&mut storage),false);
        let mut restored=BenchUpApp::with_document(Document::default(),None,true);
        restored.restore_inspector_preferences(&egui::Context::default(),Some(&storage));
        assert_eq!(restored.joinery,app.joinery);
        assert!(restored.doc.display.joinery_exploded);
        assert!(restored.joinery_dialog.members.is_none());
        assert!(!restored.project.modified);
    }

    #[test]
    fn pocket_joint_choices_save_immediately_without_model_edits() {
        use benchup_core::joinery::JointKind;
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        for kind in [JointKind::Screw, JointKind::Dowel, JointKind::PocketScrew, JointKind::Biscuit, JointKind::Domino, JointKind::Groove, JointKind::LooseTongue] {
            app.joinery.settings.kind = kind;
            app.joinery.settings.pocket_width = 0.04;
            app.joinery.settings.pocket_thickness = 0.006;
            app.joinery.settings.pocket_depth = 0.015;
            app.joinery.settings.pocket_count = 2;
            app.joinery.settings.screw_length = 0.035;
            app.joinery.settings.screw_head = 0.007;
            app.joinery.settings.screw_end_distance = 0.03;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.joinery, app.joinery);
            assert!(!restored.project.modified);
            assert!(restored.doc.model.connections.is_empty());
        }
    }

    #[test]
    fn wood_stock_defaults_persist_once_even_when_cleared() {
        let mut storage = SavedPreferences::default();
        let load = |storage: &SavedPreferences| {
            let ctx = egui::Context::default();
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.restore_startup_preferences(&ctx, Some(storage), true);
            (ctx, app)
        };
        let (ctx, mut app) = load(&storage);
        assert_eq!(app.general_settings.stock.wood.len(), 10);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(!app.project.modified);
        let (ctx, mut restored) = load(&storage);
        assert_eq!(restored.general_settings.stock.wood, app.general_settings.stock.wood);
        restored.general_settings.stock.wood.clear();
        restored.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(load(&storage).1.general_settings.stock.wood.is_empty());

        restored.general_settings.stock.add_default_wood_stock();
        storage.flushed = false;
        restored.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!restored.project.modified);
        let (ctx, mut reopened) = load(&storage);
        assert_eq!(reopened.general_settings.stock.wood.len(), 10);
        assert_eq!(
            reopened.general_settings.stock.wood,
            restored.general_settings.stock.wood
        );
        reopened.persist_inspector_changes(&ctx, Some(&mut storage), false);
        storage.flushed = false;
        reopened.general_settings.stock.add_default_wood_stock();
        reopened.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(!storage.flushed);
    }

    #[test]
    fn first_launch_shows_welcome_and_remembers_when_it_is_closed() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_startup_preferences(&ctx, Some(&storage), true);
        assert!(app.project.start_open);
        assert!(!app.release_notes.open);

        app.project.start_open = false;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);

        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_startup_preferences(&egui::Context::default(), Some(&storage), true);
        assert!(!restored.project.start_open);
        assert!(!restored.release_notes.open);

        let mut older = eframe::get_value::<InspectorPreferences>(&storage, PREFERENCE_KEY).unwrap();
        older.last_seen_release_notes = Some("0.0.0".into());
        eframe::set_value(&mut storage, PREFERENCE_KEY, &older);
        let mut updated = BenchUpApp::with_document(Document::default(), None, true);
        updated.restore_startup_preferences(&egui::Context::default(), Some(&storage), true);
        assert!(updated.release_notes.open);
    }

    #[test]
    fn project_start_restores_units_and_launcher_without_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.project.start_open = true;
        app.project.start_units_chosen = true;
        app.general_settings.default_units.length = LengthUnit::Inches;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert!(restored.project.start_open && restored.project.start_units_chosen);
        assert_eq!(restored.general_settings.default_units.length, LengthUnit::Inches);
        assert!(!restored.project.modified);
    }

    #[test]
    fn recent_projects_save_immediately_without_model_edit() {
        let defaults: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(defaults.recent_projects.is_empty());
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.project.path = Some("recent.bup".into());
        app.remember_recent_project(None);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.project.recent, app.project.recent);
        assert!(!restored.project.modified);
    }

    #[test]
    fn connection_sidebar_sections_restore_without_model_edits() {
        for key in [joinery_stage::JoinerySection::Editor.key(), "connections/fasteners"] {
            for open in [false, true] {
                let ctx = egui::Context::default();
                let mut storage = SavedPreferences::default();
                let mut app = BenchUpApp::with_document(Document::default(), None, true);
                set_section_open(&ctx, key, open);
                let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                    if key == joinery_stage::JoinerySection::Editor.key() {
                        app.switch_main_section(MainSection::Joinery, ui.ctx());
                        app.joinery_stage_sidebars(ui);
                    } else {
                        app.automatic_fasteners_sidebar(ui);
                    }
                });
                app.persist_inspector_changes(&ctx, Some(&mut storage), false);
                let restored_ctx = egui::Context::default();
                let mut restored = BenchUpApp::with_document(Document::default(), None, true);
                restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
                let _ = restored_ctx.run_test_ui(egui::RawInput::default(), |ui| {
                    assert_eq!(restored_header_open(ui, key, true), Some(open));
                });
                assert!(!restored.project.modified);
            }
        }
    }

    #[test]
    fn shaping_sharp_edges_footer_preferences_restore_without_a_model_edit() {
        let section = shaping_stage::ShapingSection::SharpEdges;
        let key = section.key();
        assert!(!section.default_open());
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(old.sharp_edges_filter.is_empty());
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.main_section = MainSection::Shaping;
        assert!(app.sharp_edges_filter.is_empty());
        app.sharp_edges_filter = "Rail".into();
        set_section_open(&ctx, key, true);
        let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
            app.shaping_stage_sidebars(ui)
        });
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        let restored_ctx = egui::Context::default();
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        let _ = restored_ctx.run_test_ui(egui::RawInput::default(), |ui| {
            assert_eq!(restored_header_open(ui, key, false), Some(true));
        });
        assert_eq!(restored.sharp_edges_filter, "Rail");
        assert!(restored.shaping_filter.is_empty());
        assert!(!restored.project.modified);
    }

    #[test]
    fn fastener_preferences_save_immediately_without_model_edit() {
        let defaults: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(defaults.fasteners, fasteners::Preferences::default());
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.fasteners.settings.pattern = benchup_core::connections::Pattern::Grid;
        app.fasteners.settings.spacing = 0.05;
        app.fasteners.open = true;
        app.fasteners.reverse = true;
        app.doc.display.fastener_face_handles = true;
        app.doc.display.fasteners = false;
        set_section_open(&ctx, "connections/fasteners", true);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        let restored_ctx = egui::Context::default();
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert_eq!(restored.fasteners, app.fasteners);
        assert!(restored.doc.display.fastener_face_handles);
        assert!(!restored.doc.display.fasteners);
        assert!(!restored.project.modified);
        let saved: InspectorPreferences = crate::identity::preference_value(&storage, PREFERENCE_KEY).unwrap();
        assert_eq!(saved.sections.get("connections/fasteners"), Some(&true));
    }

    #[test]
    fn sharing_preferences_restore_without_model_edits_and_default_for_old_settings() {
        let defaults: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(!defaults.sharing.open);
        assert!(defaults.sharing.invitation.is_empty());
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.sharing.preferences.open = true;
        app.sharing.preferences.invitation = "a".repeat(48);
        set_section_open(&ctx, "sharing_notifications", true);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        let restored_ctx = egui::Context::default();
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert_eq!(restored.sharing.preferences, app.sharing.preferences);
        let saved: InspectorPreferences = crate::identity::preference_value(&storage, PREFERENCE_KEY).unwrap();
        assert_eq!(saved.sections.get("sharing_notifications"), Some(&true));
        assert!(!restored.project.modified);
    }

    #[test]
    fn account_preferences_restore_without_a_model_edit() {
        let defaults: InspectorPreferences = serde_json::from_str(r#"{"account_server":"https://old.example"}"#).unwrap();
        assert!(!defaults.account_open);
        assert!(!defaults.account_menu_open);
        assert!(!serde_json::to_string(&defaults).unwrap().contains("account_server"));
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.account.open = true;
        app.account.menu_open = true;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&ctx, Some(&storage));
        assert!(!storage.get_string(PREFERENCE_KEY).unwrap().contains("account_server"));
        assert!(restored.account.open);
        assert!(restored.account.menu_open);
        assert!(!restored.project.modified);
    }

    #[test]
    fn history_appends_to_old_layout_and_preferences_save_without_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let previous: Vec<_> = InspectorSection::ALL
            .into_iter()
            .filter(|section| {
                !matches!(section, InspectorSection::History | InspectorSection::MaterialEstimate)
            })
            .collect();
        eframe::set_value(&mut storage, ORDER_PREFERENCE_KEY, &previous);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&ctx, Some(&storage));
        let mut expected = previous;
        expected.retain(|s| *s != InspectorSection::Outliner);
        expected.extend([
            InspectorSection::History,
            InspectorSection::MaterialEstimate,
            InspectorSection::Outliner,
        ]);
        assert_eq!(app.inspector_order.as_slice(), expected.as_slice());
        let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
            assert_eq!(restored_header_open(ui, "history", true), Some(true));
        });
        for open in [false, true] {
            set_section_open(&ctx, "history", open);
            remember_scroll(&ctx, "history_entries", egui::vec2(0., 125.));
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(!app.project.modified);
            let restored_ctx = egui::Context::default();
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
            let _ = restored_ctx.run_test_ui(egui::RawInput::default(), |ui| {
                ui.push_id("floating_history", |ui| {
                    assert_eq!(restored_header_open(ui, "history", true), Some(open));
                });
            });
            assert_eq!(restored.current_inspector_preferences(&restored_ctx)
                .scroll_positions["history_entries"], [0., 125.]);
            assert!(!restored.project.modified);
        }
    }

    #[test]
    fn estimate_header_menu_does_not_toggle_the_disclosure() {
        fn frame(ctx: &egui::Context, events: Vec<egui::Event>) -> (Rect, egui::Id, bool) {
            let mut result = None;
            let _ = ctx.run_test_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.set_width(400.);
                    let viewport = ui.clip_rect();
                    let panel = inspector_section_sized(
                        ui,
                        "Time & Cost Estimates",
                        "time_cost_estimates",
                        true,
                        None,
                        None,
                        Some(viewport),
                        |ui| {
                            ui.text_label("Estimate contents");
                        },
                    );
                    let header = panel.inner;
                    let rect = inspector_header_action_rect(header.rect, HEADER_ACTION_SIZE);
                    let mut action = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt("test_estimate_menu")
                            .layer_id(header.layer_id)
                            .max_rect(rect),
                    );
                    let clicked = egui::menu::MenuButton::from_button(
                        egui::Button::new(icons::ellipsis_atom(Palette::for_ui(&action).muted))
                            .min_size(rect.size())
                            .sense(Sense::click_and_drag()),
                    )
                    .ui(&mut action, |ui| {
                        let _ = ui.button("PDF");
                    })
                    .0
                    .clicked();
                    result = Some((rect, header.id, clicked));
                },
            );
            result.unwrap()
        }
        let ctx = egui::Context::default();
        set_section_open(&ctx, "time_cost_estimates", true);
        let (rect, id, _) = frame(&ctx, vec![]);
        let pos = rect.center();
        frame(
            &ctx,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let (_, _, clicked) = frame(
            &ctx,
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(clicked);
        assert!(
            egui::collapsing_header::CollapsingState::load(&ctx, id)
                .unwrap()
                .is_open()
        );
    }

    #[test]
    fn part_categories_open_by_default_and_restore_a_collapsed_heading() {
        let mut doc = Document::default();
        let edge = doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let rail = doc
            .model
            .make_object(&BTreeSet::from([edge]), false, "Rail")
            .unwrap();
        let material = benchup_core::MaterialId::new_v4();
        doc.model.stock_materials.insert(
            material,
            benchup_core::StockMaterial {
                name: "White oak".into(),
                dimensions: [200, 800, 20000],
                species: None,
            },
        );
        doc.model.objects.get_mut(&rail).unwrap().stock_material_id = Some(material);

        let frame = |app: &mut BenchUpApp, ctx: &egui::Context, events| {
            ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(300., 600.))),
                    events,
                    ..Default::default()
                },
                |ui| app.outliner_contents(ui, false),
            )
        };
        let text_position = |output: &egui::FullOutput, label: &str| {
            output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.job.text == label => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                _ => None,
            })
        };
        let double_click = |app: &mut BenchUpApp, ctx: &egui::Context, pos| {
            for pressed in [true, false, true, false] {
                frame(
                    app,
                    ctx,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
        };
        for (style, mut heading) in [
            (
                FaceStyle::Shaded,
                tr!("design.parts_other_shapes").to_uppercase(),
            ),
            (FaceStyle::Materials, "White oak".to_owned()),
        ] {
            let ctx = egui::Context::default();
            let mut app = BenchUpApp::with_document(doc.clone(), None, true);
            app.project.modified = false;
            app.doc.display.face_style = style;
            app.parts_grouping = if style == FaceStyle::Materials { PartsGrouping::Materials } else { PartsGrouping::Shape };
            let output = frame(&mut app, &ctx, vec![]);
            assert!(text_position(&output, "Rail").is_some());
            double_click(&mut app, &ctx, text_position(&output, &heading).unwrap());
            assert!(text_position(&frame(&mut app, &ctx, vec![]), "Rail").is_none());

            let mut storage = SavedPreferences::default();
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);

            let restored_ctx = egui::Context::default();
            let mut restored = BenchUpApp::with_document(doc.clone(), None, true);
            restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
            assert!(text_position(&frame(&mut restored, &restored_ctx, vec![]), "Rail").is_none());
            restored.outliner_filter = "rail".into();
            assert!(text_position(&frame(&mut restored, &restored_ctx, vec![]), "Rail").is_some());
            restored.outliner_filter.clear();
            if style == FaceStyle::Materials {
                heading = "Oak".into();
                restored
                    .doc
                    .model
                    .stock_materials
                    .get_mut(&material)
                    .unwrap()
                    .name = heading.clone();
            }
            let output = frame(&mut restored, &restored_ctx, vec![]);
            assert!(text_position(&output, "Rail").is_none());
            double_click(
                &mut restored,
                &restored_ctx,
                text_position(&output, &heading).unwrap(),
            );
            assert!(text_position(&frame(&mut restored, &restored_ctx, vec![]), "Rail").is_some());
        }
    }

    #[test]
    fn parts_search_uses_the_shared_field_outline_in_both_themes() {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            crate::theme::apply(&ctx);
            ctx.set_theme(theme);
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            let mut header = Rect::NOTHING;
            let mut section_right = 0.;
            let mut placeholder_color = Color32::TRANSPARENT;
            let mut outline = Stroke::NONE;
            let output = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                let colors = crate::theme::ControlPalette::for_ui(ui);
                placeholder_color = colors.muted;
                outline = Stroke::new(1., colors.border);
                ui.set_width(400.);
                section_right = ui.available_rect_before_wrap().right();
                let viewport = ui.clip_rect();
                let panel = inspector_section_sized(
                    ui,
                    "Parts",
                    "outliner",
                    true,
                    None,
                    None,
                    Some(viewport),
                    |ui| app.outliner_contents(ui, false),
                );
                header = panel.inner.rect;
            });
            let search = ctx
                .read_response(egui::Id::unique(OUTLINER_SEARCH_ID))
                .unwrap()
                .rect;
            assert!((search.left() - header.left() - 4.).abs() <= 1.);
            assert!((section_right - search.right() - 4.).abs() <= 1.);
            assert!((search.top() - header.bottom() - 6.).abs() <= 1.);
            assert!((search.height() - 32.).abs() <= 1.);
            assert!(output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Rect(rect)
                    if rect.rect == search
                        && rect.corner_radius == egui::CornerRadius::same(8)
                        && rect.fill != Color32::TRANSPARENT
                        && rect.stroke == outline)
            }));
            assert!(output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Text(text)
                    if text.galley.job.text == tr!("design.find_part")
                        && text.galley.job.sections[0].format.color == placeholder_color)
            }));
        }
    }
    use eframe::Storage;

    #[derive(Default)]
    struct SavedPreferences {
        values: std::collections::BTreeMap<String, String>,
        flushed: bool,
    }

    #[test]
    fn adding_project_materials_saves_catalog_without_editing_the_model() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let id = benchup_core::MaterialId::new_v4();
        let material = benchup_core::StockMaterial {
            name: "Example stock".into(),
            dimensions: [190, 890, 24400],
            species: None,
        };
        app.doc.model.stock_materials.insert(id, material.clone());
        let before = app.doc.model.clone();
        let count = app.general_settings.stock.wood.len();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        storage.flushed = false;
        app.add_project_materials_to_settings();
        app.add_project_materials_to_settings();
        assert_eq!(app.general_settings.stock.wood.len(), count + 1);
        assert_eq!(app.general_settings.stock.wood.iter().find(|stock| stock.id == id).unwrap().definition(), material);
        assert_eq!(app.doc.model, before);
        assert!(!app.project.modified);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.general_settings.stock.wood.iter().find(|stock| stock.id == id).unwrap().definition(), material);
    }

    #[test]
    fn parts_grouping_migrates_previous_preferences() {
        for (saved, expected) in [
            ("()", PartsGrouping::Shape),
            ("(parts_by_material:Some(true))", PartsGrouping::Materials),
            ("(parts_by_material:Some(false))", PartsGrouping::Shape),
            (
                "(parts_by_material:Some(true),parts_grouping:Some(tags))",
                PartsGrouping::Tags,
            ),
        ] {
            let mut storage = SavedPreferences::default();
            storage.set_string(PREFERENCE_KEY, saved.to_owned());
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(app.parts_grouping, expected);
        }
        let mut legacy = InspectorPreferences::default();
        legacy.display = Some(DisplaySettings {
            face_style: FaceStyle::Materials,
            ..Default::default()
        });
        let mut storage = SavedPreferences::default();
        eframe::set_value(&mut storage, PREFERENCE_KEY, &legacy);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(app.parts_grouping, PartsGrouping::Materials);
    }

    #[test]
    fn parts_grouping_restores_without_changing_design_tools_or_sections() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.set_tool(Tool::Move);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        for grouping in [PartsGrouping::Tags, PartsGrouping::Materials, PartsGrouping::Shape] {
            app.parts_grouping = grouping;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.parts_grouping, grouping);
            assert_eq!(restored.tool, Tool::Move);
            for style in [FaceStyle::Shaded, FaceStyle::Materials] {
                restored.doc.display.face_style = style;
                restored.sync_material_tools();
                assert_eq!(restored.tool, Tool::Move);
                let visibility = SectionVisibility {

                    show_router: false,
                };
                for section in [InspectorSection::EntityInfo, InspectorSection::Joints,
                    InspectorSection::Materials, InspectorSection::MaterialEstimate] {
                    assert!(section.visible(visibility));
                }
            }
        }
    }

    #[test]
    fn section_axes_survive_immediate_reload_without_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        app.doc.display.section_axes = [true, true, false];
        app.doc.display.section_planes = true;
        app.doc.display.section_offsets = [-3.5, 8.25];
        app.doc.display.section_height = 9.;
        app.doc.display.section_cuts = true;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(!app.project.modified);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.doc.display.section_axes, [true, true, false]);
        assert!(restored.doc.display.section_planes);
        assert_eq!(restored.doc.display.section_offsets, [-3.5, 8.25]);
        assert_eq!(restored.doc.display.section_height, 9.);
        assert!(restored.doc.display.section_cuts);
    }

    #[test]
    fn modal_sizes_survive_reload_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        remember_modal_size(&ctx, "general_settings", egui::vec2(820., 560.));
        remember_modal_size(&ctx, "another_dialog", egui::vec2(480., 320.));
        remember_modal_size(&ctx, "woodworking_cutting_plan", egui::vec2(1280., 820.));
        storage.flushed = false;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());
        let restored_ctx = egui::Context::default();
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert_eq!(
            modal_size(&restored_ctx, "general_settings"),
            Some(egui::vec2(820., 560.))
        );
        assert_eq!(
            modal_size(&restored_ctx, "another_dialog"),
            Some(egui::vec2(480., 320.))
        );
        assert_eq!(
            modal_size(&restored_ctx, "woodworking_cutting_plan"),
            Some(egui::vec2(1280., 820.))
        );
        assert_eq!(modal_size(&restored_ctx, "unknown"), None);
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(old.modal_sizes.is_empty());
        let legacy: InspectorPreferences = serde_json::from_str(
            r#"{"modal_positions":{"general_settings":[120.0,80.0]}}"#,
        )
        .unwrap();
        assert!(
            serde_json::to_value(legacy)
                .unwrap()
                .get("modal_positions")
                .is_none()
        );
    }

    #[test]
    fn export_scales_survive_reload_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        app.general_settings.section = settings::Section::ExportScales;
        let scales = &mut app.general_settings.export_scale;
        scales.presets[0].name = "Workshop miniature".into();
        scales.presets[0].model = 20.;
        scales.presets.pop();
        scales.choice = export_scale::Choice::Preset(scales.presets[0].id);
        scales.custom_output = "2.5".into();
        scales.custom_model = "7".into();
        let expected = scales.clone();
        storage.flushed = false;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.general_settings.export_scale, expected);
        assert_eq!(restored.general_settings.section, settings::Section::ExportScales);
        app.general_settings.export_scale.choice = export_scale::Choice::Custom;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.general_settings.export_scale.factor(), Some(2.5 / 7.));
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(old.general.export_scale, export_scale::Preferences::default());
    }

    #[test]
    fn agent_connection_survives_reload_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        app.general_settings.section = settings::Section::AgentConnection;
        app.general_settings.agent.enabled = true;
        app.general_settings.agent.port = 5000;
        storage.flushed = false;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert!(restored.general_settings.agent.enabled);
        assert_eq!(restored.general_settings.agent.port, 5000);
        assert_eq!(restored.general_settings.section, settings::Section::AgentConnection);
        // Older preferences leave the connection off.
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(!old.general.agent.enabled);
    }

    #[test]
    fn exchange_choices_survive_reload_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        app.project.import_format = "dxf".into();
        app.project.export_stl = true;
        app.project.face_svg_separate = true;
        storage.flushed = false;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.project.import_format, "dxf");
        assert!(restored.project.export_stl);
        assert!(restored.project.face_svg_separate);
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(old.import_format, "skp");
        assert!(!old.export_stl);
        assert!(!old.face_svg_separate);
        let mut invalid = old;
        invalid.import_format = "unsupported".into();
        eframe::set_value(&mut storage, PREFERENCE_KEY, &invalid);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.project.import_format, "skp");
    }

    #[test]
    fn legacy_ron_sanding_arrays_keep_the_rest_of_the_preferences() {
        #[derive(serde::Serialize)]
        struct LegacyTreatment {
            sanding: [time_estimates::Step; 6],
            sanding_after_varnish: [bool; 6],
        }
        #[derive(serde::Serialize)]
        struct LegacyPreferences {
            general: settings::GeneralSettings,
            time_estimates: LegacyTreatment,
        }
        let mut general = settings::GeneralSettings::default();
        general.stock.currency = "MXN".into();
        let old = LegacyPreferences {
            general,
            time_estimates: LegacyTreatment {
                sanding: std::array::from_fn(|_| time_estimates::Step::default()),
                sanding_after_varnish: [false; 6],
            },
        };
        let mut storage = SavedPreferences::default();
        eframe::set_value(&mut storage, PREFERENCE_KEY, &old);
        let restored = crate::identity::preference_value::<InspectorPreferences>(&storage, PREFERENCE_KEY).unwrap();
        assert_eq!(restored.general.stock.currency, "MXN");
        assert_eq!(restored.time_estimates.sanding.len(), 6);
        assert_eq!(
            restored.time_estimates.sanding_after_varnish,
            vec![false; 6]
        );
    }

    impl Storage for SavedPreferences {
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
            self.flushed = true;
        }
    }

    fn scroll_frame(
        ctx: &egui::Context,
        key: &str,
        scope: &str,
        requested: Vec2,
        content: Vec2,
    ) -> Vec2 {
        let mut offset = Vec2::ZERO;
        let _ = ctx.run_test_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(500., 400.))),
                ..Default::default()
            },
            |ui| {
                ui.push_id(scope, |ui| {
                    let scroll = restored_scroll_area(
                        ui,
                        key,
                        egui::ScrollArea::both()
                            .id_salt("test_scroll")
                            .max_width(120.)
                            .max_height(80.)
                            .auto_shrink([false, false])
                            .scroll_offset(requested),
                    )
                    .show(ui, |ui| {
                        ui.allocate_exact_size(content, Sense::hover());
                    });
                    offset = scroll.state.clamped_offset();
                    remember_scroll(ui.ctx(), key, offset);
                });
            },
        );
        offset
    }

    #[test]
    fn sticky_headers_follow_their_own_area_and_keep_disclosures_persistent() {
        #[derive(Clone, Copy)]
        struct SectionFrame {
            viewport: Rect,
            section: Rect,
            header: Rect,
        }
        fn render(
            ctx: &egui::Context,
            offsets: [f32; 2],
            events: Vec<egui::Event>,
        ) -> [SectionFrame; 2] {
            let mut frames = [SectionFrame {
                viewport: Rect::NOTHING,
                section: Rect::NOTHING,
                header: Rect::NOTHING,
            }; 2];
            let _ = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(700., 400.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.columns(2, |columns| {
                        for (index, column) in columns.iter_mut().enumerate() {
                            egui::ScrollArea::vertical()
                                .id_salt(("sticky_test", index))
                                .max_height(200.)
                                .auto_shrink([false, false])
                                .vertical_scroll_offset(offsets[index])
                                .show(column, |ui| {
                                    let viewport = ui.clip_rect();
                                    let id = ["sticky_left", "sticky_right"][index];
                                    let section = inspector_section_sized(
                                        ui,
                                        "First",
                                        id,
                                        true,
                                        None,
                                        None,
                                        Some(viewport),
                                        |ui| {
                                            ui.allocate_space(egui::vec2(180., 500.));
                                        },
                                    );
                                    frames[index] = SectionFrame {
                                        viewport,
                                        section: section.response.rect,
                                        header: section.inner.rect,
                                    };
                                    inspector_section_sized(
                                        ui,
                                        "Next",
                                        ["sticky_left_next", "sticky_right_next"][index],
                                        true,
                                        None,
                                        None,
                                        Some(viewport),
                                        |ui| {
                                            ui.allocate_space(egui::vec2(180., 300.));
                                        },
                                    );
                                });
                        }
                    });
                },
            );
            frames
        }

        let ctx = egui::Context::default();
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
        render(&ctx, [0., 0.], vec![]);
        let initial = render(&ctx, [0., 0.], vec![]);
        let scrolled = render(&ctx, [100., 0.], vec![]);
        assert_eq!(scrolled[0].header.top(), scrolled[0].viewport.top());
        assert!(scrolled[0].section.top() < scrolled[0].viewport.top());
        assert_eq!(scrolled[1].header, initial[1].header);
        let offset = initial[0].section.bottom()
            - initial[0].viewport.top()
            - initial[0].header.height() * 0.5;
        let end = render(&ctx, [offset, 0.], vec![]);
        assert!(end[0].header.top() < end[0].viewport.top());
        assert!(end[0].header.bottom() <= end[0].section.bottom());

        // Clicking the visible pinned header must update the shared disclosure
        // preference immediately, without any model edit.
        render(&ctx, [100., 0.], vec![]);
        let pinned = render(&ctx, [100., 0.], vec![])[0].header.center();
        for pressed in [true, false] {
            render(
                &ctx,
                [100., 0.],
                vec![
                    egui::Event::PointerMoved(pinned),
                    egui::Event::PointerButton {
                        pos: pinned,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.inspector_preferences.sections["sticky_left"]);
        assert!(app.inspector_preferences.sections["sticky_right"]);
        let restored_ctx = egui::Context::default();
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert!(!restored.inspector_preferences.sections["sticky_left"]);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());
    }

    #[test]
    fn sidebar_and_outliner_scroll_positions_save_immediately_and_restore_independently() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = SavedPreferences::default();
        let positions = [
            ("sidebar_left", egui::vec2(0., 110.)),
            ("sidebar_right", egui::vec2(0., 260.)),
            ("outliner_tree", egui::vec2(70., 0.)),
            ("outliner_geometry_rows/None", egui::vec2(0., 180.)),
            ("outliner_geometry_rows/Some(42)", egui::vec2(0., 340.)),
            (currency::RESULTS_SCROLL_KEY, egui::vec2(0., 120.)),
        ];
        let content = Vec2::splat(1500.);
        for (key, position) in positions {
            assert_eq!(scroll_frame(&ctx, key, key, position, content), position);
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed, "{key}");
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
        }

        let restored_ctx = egui::Context::default();
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        for (key, position) in positions {
            // Each area has a new egui scope, just as after an app restart or
            // when moving the inspector between docked and floating layouts.
            assert_eq!(
                scroll_frame(&restored_ctx, key, "floating", Vec2::ZERO, content),
                position
            );
            assert_eq!(
                scroll_frame(&restored_ctx, key, "docked", Vec2::ZERO, content),
                position
            );
        }
        storage.flushed = false;
        restored.persist_inspector_changes(&restored_ctx, Some(&mut storage), false);
        assert!(
            !storage.flushed,
            "unchanged positions must not save every frame"
        );
    }

    #[test]
    fn scroll_restoration_allows_further_scrolling_and_clamps_shorter_content() {
        let ctx = egui::Context::default();
        let content = Vec2::splat(1500.);
        let key = "sidebar_right";
        remember_scroll(&ctx, key, egui::vec2(0., 400.));
        assert_eq!(
            scroll_frame(&ctx, key, "docked", Vec2::ZERO, content).y,
            400.
        );
        // Restoration must not keep forcing the saved offset in an existing
        // scope: egui must remain free to process subsequent scrolling.
        assert_eq!(
            scroll_frame(&ctx, key, "docked", egui::vec2(0., 200.), content).y,
            200.
        );
        assert_eq!(
            scroll_frame(&ctx, key, "floating", Vec2::ZERO, content).y,
            200.
        );
        let shorter = scroll_frame(
            &ctx,
            key,
            "floating",
            egui::vec2(0., 200.),
            Vec2::splat(20.),
        );
        assert_eq!(shorter, Vec2::ZERO);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        let restored_ctx = egui::Context::default();
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert_eq!(
            scroll_frame(&restored_ctx, key, "docked", Vec2::ZERO, content),
            Vec2::ZERO
        );
    }

    #[test]
    fn scroll_positions_default_for_older_preferences_and_reject_invalid_offsets() {
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(old.scroll_positions.is_empty());
        assert_eq!(valid_scroll_position([f32::NAN, f32::INFINITY]), [0., 0.]);
        assert_eq!(valid_scroll_position([-15., f32::NEG_INFINITY]), [0., 0.]);
        let ctx = egui::Context::default();
        let mut preferences = InspectorPreferences::default();
        preferences
            .scroll_positions
            .insert("sidebar_left".into(), [-10., 75.]);
        let mut storage = SavedPreferences::default();
        eframe::set_value(&mut storage, PREFERENCE_KEY, &preferences);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(
            restored
                .current_inspector_preferences(&ctx)
                .scroll_positions["sidebar_left"],
            [0., 75.]
        );
        assert_eq!(
            scroll_frame(&ctx, "sidebar_left", "left", Vec2::ZERO, Vec2::splat(1500.)),
            egui::vec2(0., 75.)
        );
    }

    #[test]
    fn outliner_virtualized_geometry_lists_restore_their_own_scroll_positions() {
        let ctx = egui::Context::default();
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
        let mut doc = Document::default();
        let mut grouped = BTreeSet::new();
        for index in 0..100 {
            let point = DVec3::Y * index as f64 * 2.;
            let edge = doc.model.add_edge(point, point + DVec3::X).unwrap();
            if index < 50 {
                grouped.insert(edge);
            }
        }
        let group = doc.model.make_object(&grouped, false, "Group").unwrap();
        let child_key = format!("outliner_geometry_rows/{:?}", Some(group));
        set_section_open(&ctx, &format!("outliner_object/{group}"), true);
        set_section_open(&ctx, "outliner_geometry/None", true);
        remember_scroll(&ctx, "outliner_geometry_rows/None", egui::vec2(0., 120.));
        remember_scroll(&ctx, &child_key, egui::vec2(0., 240.));
        let mut app = BenchUpApp::with_document(doc.clone(), None, true);
        let render = |ctx: &egui::Context, app: &mut BenchUpApp| {
            let _ = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(300., 900.))),
                    ..Default::default()
                },
                |ui| app.outliner_contents(ui, false),
            );
        };
        render(&ctx, &mut app);
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        let restored_ctx = egui::Context::default();
        restored_ctx.style_mut_of(restored_ctx.theme(), |style| style.animation_time = 0.);
        let mut restored = BenchUpApp::with_document(doc, None, true);
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        render(&restored_ctx, &mut restored);
        let preferences = restored.current_inspector_preferences(&restored_ctx);
        assert!(preferences.sections["outliner_geometry/None"]);
        let positions = preferences.scroll_positions;
        assert_eq!(positions["outliner_geometry_rows/None"], [0., 120.]);
        assert_eq!(positions[&child_key], [0., 240.]);
        assert!(restored.dirty_since.is_none());
    }

    #[test]
    fn lone_sections_stay_open_and_preserve_the_saved_disclosure() {
        fn render(
            ctx: &egui::Context,
            size: Vec2,
            fill: bool,
            events: Vec<egui::Event>,
        ) -> (bool, Rect, Rect) {
            let mut body_visible = false;
            let mut panel = Rect::NOTHING;
            let mut header = Rect::NOTHING;
            let _ = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 900.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let mut section_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .scope_id(egui::Id::unique("lone_section_test"))
                            .max_rect(Rect::from_min_size(egui::pos2(24., 24.), size)),
                    );
                    let response = inspector_section_sized(
                        &mut section_ui,
                        "Components",
                        "components",
                        true,
                        None,
                        fill.then_some(size.y),
                        Some(Rect::from_min_size(Pos2::ZERO, size + Vec2::splat(48.))),
                        |ui| {
                            body_visible = true;
                            ui.text_label("Contents");
                        },
                    );
                    panel = response.response.rect;
                    header = response.inner.rect;
                },
            );
            (body_visible, panel, header)
        }
        let ctx = egui::Context::default();
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
        let size = egui::vec2(320., 400.);
        set_section_open(&ctx, "components", false);
        let (visible, panel, header) = render(&ctx, size, true, vec![]);
        assert!(visible);
        assert!((panel.size() - size).length() < 0.5, "{panel:?}");
        let pos = header.center();
        for pressed in [true, false] {
            render(
                &ctx,
                size,
                true,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        let (body_visible, panel, _) = render(&ctx, size, true, vec![]);
        assert!(body_visible);
        assert!((panel.size() - size).length() < 0.5, "{panel:?}");
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        let restored_ctx = egui::Context::default();
        app.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert!(render(&restored_ctx, size, true, vec![]).0);
        assert!(!render(&restored_ctx, size, false, vec![]).0);
        assert!(!app.project.modified);
    }

    #[test]
    fn saved_order_survives_recreating_the_app() {
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.inspector_order.rotate_left(2);
        let order = app.inspector_order;
        eframe::App::save(&mut app, &mut storage);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        drop(app);

        let mut refreshed = BenchUpApp::with_document(Document::default(), None, true);
        refreshed.inspector_order = restore_order(Some(&storage));
        assert_eq!(refreshed.inspector_order, order);
    }

    #[test]
    fn every_active_tool_persists_immediately_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        // Select also needs to save after another tool, rather than only being
        // restored by the default for an empty preference store.
        for tool in Tool::ALL.into_iter().rev() {
            app.main_section = if tool == Tool::Clean {
                MainSection::Shaping
            } else {
                MainSection::Design
            };
            storage.flushed = false;
            app.set_tool(tool);
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed, "{tool:?}");
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.tool, tool);
            assert_eq!(
                ToolPreferences::capture(&restored),
                ToolPreferences::capture(&app)
            );
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            assert!(!restored.project.modified);
            assert!(restored.dirty_since.is_none());
        }
    }

    #[test]
    fn sketch_stock_choice_persists_without_a_model_edit() {
        let defaults: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(defaults.sketch_stock_id, None);

        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.general_settings.stock.wood = vec![stock_settings::Stock::default(), stock_settings::Stock::default()];
        let first = app.general_settings.stock.wood[0].id;
        let chosen = app.general_settings.stock.wood[1].id;
        app.set_tool(Tool::Sketch);
        assert_eq!(app.sketch_stock().unwrap().id, first);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);

        storage.flushed = false;
        app.sketch_stock_id = Some(chosen);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.doc.history.undo_label().is_none());

        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.tool, Tool::Sketch);
        assert_eq!(restored.sketch_stock().unwrap().id, chosen);
        restored.general_settings.stock.wood.retain(|stock| stock.id != chosen);
        assert_eq!(restored.sketch_stock().unwrap().id, first);
    }

    #[test]
    fn stock_dimension_defaults_and_viewport_overrides_persist_without_model_edits() {
        use stock_settings::{DimensionLockOverrides, DimensionLocks, Stock};

        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(old.sketch_stock_lock_overrides.is_empty());

        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let first = Stock::default();
        let second = Stock::default();
        let ids = [first.id, second.id];
        app.general_settings.stock.wood = vec![first, second];
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);

        let defaults = DimensionLocks { thickness: false, width: true, length: true };
        storage.flushed = false;
        app.general_settings.stock.wood[0].dimension_locks = defaults;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);

        storage.flushed = false;
        app.sketch_stock_lock_overrides.insert(ids[0], DimensionLockOverrides {
            thickness: Some(true),
            width: Some(false),
            length: None,
        });
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.doc.history.undo_label().is_none());

        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        let stock = restored.sketch_stock().unwrap();
        assert_eq!(stock.dimension_locks, defaults);
        assert_eq!(restored.sketch_stock_locks(stock), DimensionLocks {
            thickness: true,
            width: false,
            length: true,
        });
        restored.sketch_stock_id = Some(ids[1]);
        assert_eq!(restored.sketch_stock_locks(restored.sketch_stock().unwrap()), DimensionLocks::default());
    }

    #[test]
    fn sidebar_tab_survives_immediate_reload_without_changing_group_emphasis() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        for enabled in [false, true] {
            let _ = ctx.run_test_ui(
                egui::RawInput {
                    events: [true, false]
                        .map(|pressed| egui::Event::Key {
                            key: Key::Tab,
                            physical_key: None,
                            pressed,
                            repeat: false,
                            modifiers: egui::Modifiers::NONE,
                        })
                        .to_vec(),
                    ..Default::default()
                },
                |_| app.keyboard(&ctx),
            );
            assert_eq!(app.inspector, enabled);
            assert!(app.doc.display.group_emphasis);
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.inspector, enabled);
            assert!(restored.doc.display.group_emphasis);
        }
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(old.visible);
    }

    #[test]
    fn group_emphasis_survives_immediate_reload_and_project_changes() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        for enabled in [false, true] {
            app.doc.display.group_emphasis = enabled;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.doc.display.group_emphasis, enabled);
            restored.new_model(&ctx);
            assert_eq!(restored.doc.display.group_emphasis, enabled);
            restored.replace_project(Document::default(), None, &ctx);
            assert_eq!(restored.doc.display.group_emphasis, enabled);
        }
        let old: DisplaySettings = serde_json::from_str("{}").unwrap();
        assert!(old.group_emphasis);
    }

    #[test]
    fn group_names_save_without_model_edits_and_default_off() {
        let old: DisplaySettings = serde_json::from_str("{}").unwrap();
        assert!(!old.group_names);
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        for enabled in [true, false] {
            app.doc.display.group_names = enabled;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.doc.display.group_names, enabled);
            restored.new_model(&ctx);
            assert_eq!(restored.doc.display.group_names, enabled);
        }
    }

    #[test]
    fn selected_dimensions_restore_without_model_edits_and_default_on() {
        let old: DisplaySettings = serde_json::from_str("{}").unwrap();
        assert!(old.selected_dimensions);
        let old: DisplaySettings = serde_json::from_str(r#"{"face_side_lengths":true}"#).unwrap();
        assert!(old.selected_dimensions);
        let saved: DisplaySettings = serde_json::from_str(r#"{"selected_dimensions":false}"#).unwrap();
        assert!(!saved.selected_dimensions);
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        storage.set_string(PREFERENCE_KEY, "(display:Some((face_side_lengths:true)))".into());
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert!(app.doc.display.selected_dimensions);
        for enabled in [false, true] {
            app.doc.display.selected_dimensions = enabled;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&ctx, Some(&storage));
            assert_eq!(restored.doc.display.selected_dimensions, enabled);
            restored.new_model(&ctx);
            assert_eq!(restored.doc.display.selected_dimensions, enabled);
        }
    }

    #[test]
    fn dimension_input_overlay_restores_without_model_edits_and_defaults_on() {
        let old: DisplaySettings = serde_json::from_str("{}").unwrap();
        assert!(old.dimension_input_overlay);
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        for enabled in [false, true] {
            app.doc.display.dimension_input_overlay = enabled;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&ctx, Some(&storage));
            assert_eq!(restored.doc.display.dimension_input_overlay, enabled);
            restored.new_model(&ctx);
            assert_eq!(restored.doc.display.dimension_input_overlay, enabled);
        }
    }

    #[test]
    fn grain_direction_visibility_and_tool_restore_without_model_edits() {
        let old: DisplaySettings = serde_json::from_str("{}").unwrap();
        assert!(!old.grain_direction);
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.set_tool(Tool::GrainDirection);
        for enabled in [true, false] {
            app.doc.display.grain_direction = enabled;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.tool, Tool::GrainDirection);
            assert_eq!(restored.doc.display.grain_direction, enabled);
            let mut project = Document::default();
            project.display.grain_direction = !enabled;
            restored.replace_project(project, None, &ctx);
            assert_eq!(restored.doc.display.grain_direction, enabled);
            restored.new_model(&ctx);
            assert_eq!(restored.doc.display.grain_direction, enabled);
        }
    }

    #[test]
    fn grid_and_wood_joinery_defaults_and_persistence_without_model_edits() {
        let old: DisplaySettings = serde_json::from_str("{}").unwrap();
        assert!(old.grid);
        assert!(old.grid_fade_beyond_model);
        assert!(!old.wood_joinery);
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        assert!(!app.doc.display.wood_joinery);
        for enabled in [true, false] {
            app.doc.display.grid = enabled;
            app.doc.display.grid_fade_beyond_model = enabled;
            app.doc.display.wood_joinery = enabled;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.doc.display.grid, enabled);
            assert_eq!(restored.doc.display.grid_fade_beyond_model, enabled);
            assert_eq!(restored.doc.display.wood_joinery, enabled);
            restored.new_model(&ctx);
            assert_eq!(restored.doc.display.grid, enabled);
            assert_eq!(restored.doc.display.grid_fade_beyond_model, enabled);
            assert_eq!(restored.doc.display.wood_joinery, enabled);
        }
    }

    #[test]
    fn ground_shadow_saves_immediately_and_defaults_on() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        assert!(app.doc.display.ground_shadow);
        let old: DisplaySettings = serde_json::from_str(r#"{"shadows":false}"#).unwrap();
        assert!(old.ground_shadow);

        for enabled in [false, true] {
            app.doc.display.ground_shadow = enabled;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.doc.display.ground_shadow, enabled);
            assert!(!restored.doc.display.shadows);
            let mut project = Document::default();
            project.display.ground_shadow = !enabled;
            restored.replace_project(project, None, &ctx);
            assert_eq!(restored.doc.display.ground_shadow, enabled);
            restored.new_model(&ctx);
            assert_eq!(restored.doc.display.ground_shadow, enabled);
        }
    }

    #[test]
    fn shadow_antialiasing_saves_immediately_and_defaults_on() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        for enabled in [false, true] {
            app.doc.display.shadow_antialiasing = enabled;
            app.general_settings.section = settings::Section::Rendering;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.doc.display.shadow_antialiasing, enabled);
            assert_eq!(restored.general_settings.section, settings::Section::Rendering);
            restored.new_model(&ctx);
            assert_eq!(restored.doc.display.shadow_antialiasing, enabled);
            // Opening a project restores that project's display settings;
            // only new projects inherit the remembered display preference.
            let mut project = Document::default();
            project.display.shadow_antialiasing = !enabled;
            restored.replace_project(project, None, &ctx);
            assert_eq!(restored.doc.display.shadow_antialiasing, !enabled);
        }
        let old: DisplaySettings = serde_json::from_str("{}").unwrap();
        assert!(old.shadow_antialiasing);
        let previous: DisplaySettings = serde_json::from_str(r#"{"antialiasing":false}"#).unwrap();
        assert!(!previous.shadow_antialiasing);
    }

    #[test]
    fn frame_rate_rendering_settings_save_immediately_and_default_off() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        for enabled in [true, false] {
            app.general_settings.show_fps = enabled;
            app.general_settings.section = settings::Section::Rendering;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.general_settings.show_fps, enabled);
            assert_eq!(restored.general_settings.section, settings::Section::Rendering);
        }
        let old: settings::GeneralSettings = serde_json::from_str("{}").unwrap();
        assert!(!old.show_fps);
    }

    #[test]
    fn saved_diagnostics_page_restores_as_rendering_without_losing_preferences() {
        let mut storage = SavedPreferences::default();
        let mut legacy = InspectorPreferences::default();
        legacy.general.section = settings::Section::Rendering;
        legacy.general.show_fps = true;
        legacy.general.orbit_speed = 2.;
        eframe::set_value(&mut storage, PREFERENCE_KEY, &legacy);
        // Exercise the storage format used by desktop and browser installs.
        let saved = storage.values.get_mut(PREFERENCE_KEY).unwrap();
        assert!(saved.contains("Rendering"));
        *saved = saved.replacen("Rendering", "Diagnostics", 1);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(app.general_settings.section, settings::Section::Rendering);
        assert!(app.general_settings.show_fps);
        assert_eq!(app.general_settings.orbit_speed, 2.);
    }

    #[test]
    fn shadows_and_sun_save_together_and_default_off_for_older_preferences() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        for visible in [true, false] {
            app.doc.display.shadows = visible;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.doc.display.shadows, visible);
            restored.new_model(&ctx);
            assert_eq!(restored.doc.display.shadows, visible);
        }
        let old: DisplaySettings = serde_json::from_str("{}").unwrap();
        assert!(!old.shadows);
    }

    #[test]
    fn axis_lock_reset_preference_saves_without_model_edits_and_defaults_on() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        assert!(app.general_settings.reset_axis_locks_on_action);
        for enabled in [false, true] {
            app.general_settings.reset_axis_locks_on_action = enabled;
            app.general_settings.section = settings::Section::Tools;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.general_settings.reset_axis_locks_on_action, enabled);
            assert_eq!(restored.general_settings.section, settings::Section::Tools);
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(!storage.flushed);
        }
        for json in ["{}", r#"{"general":{}}"#] {
            let old: InspectorPreferences = serde_json::from_str(json).unwrap();
            assert!(old.general.reset_axis_locks_on_action);
        }
    }

    #[test]
    fn auto_group_preference_saves_without_model_edits_and_defaults_off() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        assert!(!app.general_settings.auto_group_new_shapes);
        for enabled in [true, false] {
            app.general_settings.auto_group_new_shapes = enabled;
            app.general_settings.section = settings::Section::Tools;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let saved: InspectorPreferences = crate::identity::preference_value(&storage, PREFERENCE_KEY).unwrap();
            assert_eq!(saved.general.auto_group_new_shapes, enabled);
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.general_settings.auto_group_new_shapes, enabled);
            assert_eq!(restored.general_settings.section, settings::Section::Tools);
            restored.new_model(&ctx);
            assert_eq!(restored.general_settings.auto_group_new_shapes, enabled);
            restored.replace_project(Document::default(), None, &ctx);
            assert_eq!(restored.general_settings.auto_group_new_shapes, enabled);
            assert!(!restored.project.modified);
        }
        for json in [
            "{}",
            r#"{"general":{}}"#,
            r#"{"general":{"reset_axis_locks_on_action":false}}"#,
        ] {
            let old: InspectorPreferences = serde_json::from_str(json).unwrap();
            assert!(!old.general.auto_group_new_shapes);
        }
    }

    #[test]
    fn cancelled_action_persists_cleared_locks_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.set_tool(Tool::Line);
        app.toggle_axis_lock(Axis::X, &ctx);
        app.toggle_axis_lock(Axis::Y, &ctx);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        app.stop_drawing();
        storage.flushed = false;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!((restored.lock, restored.second_lock), (None, None));
    }

    #[test]
    fn two_axis_locks_save_without_model_edits_and_restore_older_preferences() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.set_tool(Tool::Line);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        for axis in [Axis::X, Axis::Y, Axis::X, Axis::Y] {
            app.toggle_axis_lock(axis, &ctx);
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!((restored.lock, restored.second_lock), (app.lock, app.second_lock));
        }
        let old: ToolPreferences = serde_json::from_str(r#"{"axis_lock":"Y"}"#).unwrap();
        old.restore(&mut app);
        assert_eq!((app.lock, app.second_lock), (Some(Axis::Y), None));
        let defaults: ToolPreferences = serde_json::from_str("{}").unwrap();
        defaults.restore(&mut app);
        assert_eq!((app.lock, app.second_lock), (None, None));
        for invalid in [
            r#"{"axis_lock":"X","second_axis_lock":"X"}"#,
            r#"{"second_axis_lock":"Y"}"#,
        ] {
            let prefs: ToolPreferences = serde_json::from_str(invalid).unwrap();
            prefs.restore(&mut app);
            assert!(app.second_lock.is_none());
        }
    }

    #[test]
    fn each_additional_option_saves_independently_without_a_model_edit() {
        let options: [(&str, fn(&mut BenchUpApp)); 23] = [
            ("measurement snapping", |app| app.snap_to_measurements = true),
            ("guide snapping", |app| app.snap_to_guide = false),
            ("face center snapping", |app| app.snap_to_face_center = false),
            ("axis snapping", |app| app.doc.snap_to_axes = false),
            ("edge snapping", |app| app.snap_to_edge = false),
            ("face snapping", |app| app.snap_to_face = false),
            ("grid snapping", |app| app.snap_to_grid = true),
            ("visible-only snapping", |app| app.snap_only_visible = true),
            ("axis lock", |app| app.lock = Some(Axis::Y)),
            ("push/pull axis lock", |app| {
                app.set_tool(Tool::PushPull);
                app.lock = Some(Axis::X);
            }),
            ("shortcut filter", |app| app.shortcut_filter = "Move".into()),
            ("stock rotation", |app| {
                app.project.cutting_plan_layout.allow_rotation = false
            }),
            ("wood grain direction", |app| {
                app.project.cutting_plan_layout.respect_grain = false
            }),
            ("show wood joinery", |app| {
                app.project.cutting_plan_layout.show_joinery = true
            }),
            ("sheet width", |app| {
                app.project.cutting_plan_layout.sheet_width_mm = 600.
            }),
            ("sheet length", |app| {
                app.project.cutting_plan_layout.sheet_length_mm = 1200.
            }),
            ("board length", |app| {
                app.project.cutting_plan_layout.board_length_mm = 3600.
            }),
            ("saw kerf", |app| {
                app.project.cutting_plan_layout.kerf_mm = 4.5
            }),
            ("edge trim", |app| {
                app.project.cutting_plan_layout.edge_trim_mm = 3.
            }),
            ("layout strategy", |app| {
                app.project.cutting_plan_layout.strategy = crate::cutting_layout::Strategy::LargestOffcut
            }),
            ("used-area cost", |app| app.project.cutting_plan_used_area_cost = true),
            ("whole project scope", |app| {
                app.project.cutting_plan_selection_preference = Some(false)
            }),
            ("selected parts scope", |app| {
                app.project.cutting_plan_selection_preference = Some(true)
            }),
        ];
        for (name, change) in options {
            let ctx = egui::Context::default();
            let mut storage = SavedPreferences::default();
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            storage.flushed = false;
            change(&mut app);
            let expected = app.current_inspector_preferences(&ctx);
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed, "{name}");
            assert!(!app.project.modified, "{name}");
            assert!(app.dirty_since.is_none(), "{name}");
            let restored_ctx = egui::Context::default();
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
            assert_eq!(
                restored.current_inspector_preferences(&restored_ctx),
                expected,
                "{name}"
            );
            assert!(!restored.project.modified, "{name}");
            assert!(
                restored.project.workshop_labels_selection.is_none(),
                "restoring scope must not open a modal"
            );
            storage.flushed = false;
            restored.persist_inspector_changes(&restored_ctx, Some(&mut storage), false);
            assert!(
                !storage.flushed,
                "{name}: unchanged settings must not write every frame"
            );
        }
    }

    #[test]
    fn new_and_older_preferences_keep_existing_snapping_defaults() {
        for (json, geometry) in [
            ("{}", true),
            (r#"{"snapping":{"geometry":false,"axes":true}}"#, false),
            (r#"{"snapping":{"edges":false,"faces":false,"face_centers":false}}"#, false),
        ] {
            let preferences: InspectorPreferences = serde_json::from_str(json).unwrap();
            let mut storage = SavedPreferences::default();
            eframe::set_value(&mut storage, PREFERENCE_KEY, &preferences);
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            assert!(!app.snap_to_grid);
            assert!(!app.snap_only_visible);
            assert!(app.snap_to_guide);
            assert!(app.snap_to_edge);
            assert!(app.snap_to_face);
            app.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert!(!app.snap_to_grid);
            assert!(!app.snap_only_visible);
            assert_eq!(app.snap_to_edge, geometry);
            assert_eq!(app.snap_to_face, geometry);
            assert_eq!(app.snap_to_face_center, geometry);
            assert_eq!(app.doc.snap_to_geometry, geometry);
            assert_eq!(app.snap_to_guide, geometry);
        }
    }

    #[test]
    fn geometry_targets_restore_every_combination_without_a_model_edit() {
        for edges in [false, true] {
            for faces in [false, true] {
                for centers in [false, true] {
                    let ctx = egui::Context::default();
                    let mut storage = SavedPreferences::default();
                    let mut app = BenchUpApp::with_document(Document::default(), None, true);
                    app.persist_inspector_changes(&ctx, Some(&mut storage), false);
                    storage.flushed = false;
                    app.snap_to_edge = edges;
                    app.snap_to_face = faces;
                    app.snap_to_face_center = centers;
                    app.sync_geometry_snapping();
                    app.persist_inspector_changes(&ctx, Some(&mut storage), false);
                    assert_eq!(storage.flushed, !(edges && faces && centers));
                    assert!(!app.project.modified);
                    assert!(app.dirty_since.is_none());
                    let mut restored = BenchUpApp::with_document(Document::default(), None, true);
                    restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
                    assert_eq!(restored.snap_to_edge, edges);
                    assert_eq!(restored.snap_to_face, faces);
                    assert_eq!(restored.snap_to_face_center, centers);
                    assert_eq!(restored.doc.snap_to_geometry, edges || faces || centers);
                }
            }
        }
    }

    #[test]
    fn legacy_master_off_migrates_to_targets_that_can_be_enabled_independently() {
        let ctx = egui::Context::default();
        let preferences: InspectorPreferences = serde_json::from_str(
            r#"{"snapping":{"geometry":false,"edges":true,"faces":true,"face_centers":true}}"#,
        )
        .unwrap();
        let mut storage = SavedPreferences::default();
        eframe::set_value(&mut storage, PREFERENCE_KEY, &preferences);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert!(!app.snap_to_edge);
        assert!(!app.snap_to_face);
        assert!(!app.snap_to_face_center);
        app.snap_to_face_center = true;
        app.sync_geometry_snapping();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert!(!restored.snap_to_edge);
        assert!(!restored.snap_to_face);
        assert!(restored.snap_to_face_center);
        assert!(restored.doc.snap_to_geometry);
    }

    #[test]
    fn older_and_invalid_export_preferences_keep_safe_defaults() {
        let ctx = egui::Context::default();
        for json in [
            "{}",
            r#"{"cutting_plan":{"layout":{"kerf_mm":5.0}}}"#,
            r#"{"cutting_plan":{"group_stock":false,"layout":{"kerf_mm":4.5}}}"#,
            r#"{"cutting_plan":{"layout":{"edge_trim_mm":2.0,"strategy":"rip_first"}}}"#,
            r#"{"cutting_plan":{"used_area_cost":true,"layout":{"used_area_cost":true}}}"#,
        ] {
            let preferences: InspectorPreferences = serde_json::from_str(json).unwrap();
            assert!(preferences.snapping.is_none());
            assert!(preferences.shortcut_filter.is_empty());
            assert!(preferences.cutting_plan.selection.is_none());
            assert!(preferences.cutting_plan.layout.validate().is_ok());
            assert!(preferences.cutting_plan.layout.respect_grain);
            assert!(!preferences.cutting_plan.layout.show_joinery);
            let mut storage = SavedPreferences::default();
            eframe::set_value(&mut storage, PREFERENCE_KEY, &preferences);
            let mut doc = Document::default();
            doc.snap_to_geometry = false;
            doc.snap_to_axes = false;
            let mut restored = BenchUpApp::with_document(doc, None, true);
            restored.restore_inspector_preferences(&ctx, Some(&storage));
            assert!(!restored.doc.snap_to_geometry);
            assert!(!restored.doc.snap_to_axes);
            assert_eq!(
                restored.project.cutting_plan_layout,
                preferences.cutting_plan.layout
            );
        }
        let mut preferences = InspectorPreferences::default();
        preferences.cutting_plan.layout.sheet_width_mm = -1.;
        let mut storage = SavedPreferences::default();
        eframe::set_value(&mut storage, PREFERENCE_KEY, &preferences);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(
            restored.project.cutting_plan_layout,
            crate::cutting_layout::Settings::default()
        );
    }

    #[test]
    fn closing_shortcuts_keeps_the_saved_search_filter() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.help = true;
        app.shortcut_filter = "Move".into();
        let _ = ctx.run_test_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |_| app.keyboard(&ctx),
        );
        assert!(!app.help);
        assert_eq!(app.shortcut_filter, "Move");
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.shortcut_filter, "Move");
    }

    #[test]
    fn rotate_and_its_locks_restore_after_an_immediate_save_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.set_tool(Tool::Rotate);
        app.toggle_axis_lock(Axis::X, &ctx);
        app.toggle_axis_lock(Axis::Y, &ctx);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.tool, Tool::Rotate);
        assert_eq!(restored.plane_lock(), Some(Axis::Z));
        assert!(restored.modeling.is_none());
        assert_eq!(restored.general_settings.tool_shortcut(Tool::Rotate), "Q");
        let defaults: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(defaults.tools.active, Tool::Select);
        assert_eq!(defaults.tools.axis_lock, None);
    }

    #[test]
    fn arc_tool_choice_saves_immediately_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.set_tool(Tool::Arc);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.tool, Tool::Arc);
        assert_eq!(restored.drawing_tool, Tool::Arc);
        assert!(restored.drawing.is_none());
    }

    #[test]
    fn tool_menu_choices_and_options_restore_without_transient_state() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.set_tool(Tool::Polygon);
        app.set_tool(Tool::Text);
        app.set_tool(Tool::Trim);
        app.set_tool(Tool::Move);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        for sides in [3, 17, 64] {
            storage.flushed = false;
            app.polygon_sides = sides;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.polygon_sides, sides);
            assert_eq!(restored.drawing_tool, Tool::Polygon);
            assert_eq!(restored.measurement_tool, Tool::Text);
            assert_eq!(restored.solid_tool, Tool::Trim);
        }
        app.move_copy = true;
        app.paint_color = [10, 20, 30];
        app.paint_target = PaintTarget::Group;
        app.line_start = Some(DVec3::X);
        app.solid_first = Some(123);
        app.selected.insert(123);
        app.length_input = "2m".into();
        storage.flushed = false;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.tool, Tool::Move);
        assert!(restored.move_copy);
        assert_eq!(restored.paint_color, [10, 20, 30]);
        assert_eq!(restored.paint_target, PaintTarget::Group);
        assert!(restored.line_start.is_none());
        assert!(restored.solid_first.is_none());
        assert!(restored.selected.is_empty());
        assert!(restored.length_input.is_empty());
        assert_eq!(
            serde_json::to_value(&restored.doc).unwrap(),
            serde_json::to_value(Document::default()).unwrap()
        );

        // Turning an option back off must save just as promptly as enabling it.
        storage.flushed = false;
        app.move_copy = false;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert!(!restored.move_copy);
    }

    #[test]
    fn older_tool_preferences_keep_defaults_and_invalid_options_are_normalized() {
        for json in ["{}", r#"{"tools":{}}"#] {
            let preferences: InspectorPreferences = serde_json::from_str(json).unwrap();
            let mut storage = SavedPreferences::default();
            eframe::set_value(&mut storage, PREFERENCE_KEY, &preferences);
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(ToolPreferences::capture(&app), ToolPreferences::default());
        }
        for (sides, expected) in [(0, 3), (usize::MAX, 64)] {
            let mut preferences = InspectorPreferences::default();
            preferences.tools = ToolPreferences {
                active: Tool::Polygon,
                drawing: Tool::Paint,
                measurement: Tool::Line,
                solid: Tool::Select,
                advanced: Tool::Select,
                polygon_sides: sides,
                ..Default::default()
            };
            let mut storage = SavedPreferences::default();
            eframe::set_value(&mut storage, PREFERENCE_KEY, &preferences);
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(app.tool, Tool::Polygon);
            assert_eq!(app.drawing_tool, Tool::Polygon);
            assert_eq!(app.measurement_tool, Tool::Dimensions);
            assert_eq!(app.solid_tool, Tool::Union);
            assert_eq!(app.advanced_tool, Tool::Scale);
            assert_eq!(app.polygon_sides, expected);
        }
    }

    #[test]
    fn paint_target_persists_immediately_and_older_preferences_default_to_face() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        assert_eq!(app.paint_target, PaintTarget::Face);
        for target in [PaintTarget::Group, PaintTarget::Face] {
            storage.flushed = false;
            app.paint_target = target;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.paint_target, target);
        }
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(old.paint_target, PaintTarget::Face);
    }

    #[test]
    fn screenshot_options_persist_immediately_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let settings = crate::screenshots::Settings {
            views: [true, false, false, true, true, false, false, false],
            combined: false,
            paper: crate::screenshots::Paper::Tabloid,
            landscape: false,
            format: crate::screenshots::Format::Pdf,
            dpi: 300,
        };
        app.screenshot.settings = settings.clone();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(!app.project.modified);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.screenshot.settings, settings);
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(old.screenshot, crate::screenshots::Settings::default());
    }

    #[test]
    fn outliner_search_persists_immediately_and_defaults_to_empty() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.outliner_filter = "Handle".into();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);

        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.outliner_filter, "Handle");
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(old.outliner_filter.is_empty());

        restored.outliner_filter.clear();
        restored.persist_inspector_changes(&ctx, Some(&mut storage), false);
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert!(app.outliner_filter.is_empty());
    }

    #[test]
    fn find_shortcut_reveals_and_focuses_outliner_and_persists_expansion() {
        for width in [1440., 800.] {
            for modifiers in [
                egui::Modifiers::CTRL,
                egui::Modifiers {
                    ctrl: true,
                    command: true,
                    ..Default::default()
                },
                egui::Modifiers {
                    mac_cmd: true,
                    command: true,
                    ..Default::default()
                },
            ] {
                let ctx = egui::Context::default();
                ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
                let mut app = BenchUpApp::with_document(Document::default(), None, true);
                app.outliner_filter = "Cabinet".into();
                set_section_open(&ctx, "outliner", false);
                let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(width, 900.)));
                let mut other_text = String::new();
                let _ = ctx.run_test_ui(
                    egui::RawInput {
                        screen_rect,
                        ..Default::default()
                    },
                    |ui| {
                        app.inspector_panel(ui);
                        ui.add(egui::TextEdit::singleline(&mut other_text))
                            .request_focus();
                    },
                );
                assert!(ctx.egui_wants_keyboard_input());
                app.inspector = false;
                let _ = ctx.run_test_ui(
                    egui::RawInput {
                        screen_rect,
                        events: vec![
                            egui::Event::ModifiersChanged(modifiers),
                            egui::Event::Key {
                                key: Key::F,
                                physical_key: None,
                                pressed: true,
                                repeat: false,
                                modifiers,
                            },
                        ],
                        ..Default::default()
                    },
                    |ui| {
                        app.keyboard(&ctx);
                        assert!(!ctx.input(|input| input.key_pressed(Key::F)));
                        app.inspector_panel(ui);
                    },
                );
                // Allow newly opened windows and disclosures to finish their layout.
                for _ in 0..2 {
                    let _ = ctx.run_test_ui(
                        egui::RawInput {
                            screen_rect,
                            ..Default::default()
                        },
                        |ui| {
                            app.inspector_panel(ui);
                        },
                    );
                }
                assert!(app.inspector);
                assert!(!app.focus_outliner_search);
                assert_eq!(
                    ctx.memory(|memory| memory.focused()),
                    Some(egui::Id::unique(OUTLINER_SEARCH_ID))
                );
                assert_eq!(app.outliner_filter, "Cabinet");
                assert_eq!(app.tool, Tool::Select);

                let mut storage = SavedPreferences::default();
                app.persist_inspector_changes(&ctx, Some(&mut storage), false);
                assert!(!app.project.modified);
                let restored_ctx = egui::Context::default();
                let mut restored = BenchUpApp::with_document(Document::default(), None, true);
                restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
                assert!(restored.inspector);
                assert!(
                    restored
                        .current_inspector_preferences(&restored_ctx)
                        .sections["outliner"]
                );
            }
        }
    }

    #[test]
    fn unavailable_or_invalid_saved_order_uses_all_default_sections() {
        assert_eq!(restore_order(None), InspectorSection::ALL);
        let mut storage = SavedPreferences::default();
        assert_eq!(restore_order(Some(&storage)), InspectorSection::ALL);
        storage.set_string(ORDER_PREFERENCE_KEY, "corrupt preferences".into());
        assert_eq!(restore_order(Some(&storage)), InspectorSection::ALL);
        eframe::set_value(
            &mut storage,
            ORDER_PREFERENCE_KEY,
            &[InspectorSection::Materials; 5],
        );
        assert_eq!(restore_order(Some(&storage)), InspectorSection::ALL);
        eframe::set_value(
            &mut storage,
            ORDER_PREFERENCE_KEY,
            &InspectorSection::ALL[..4].to_vec(),
        );
        assert_eq!(restore_order(Some(&storage)), InspectorSection::ALL);
    }

    #[test]
    fn general_settings_save_immediately_and_restore_without_model_edits() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.general_settings.section = settings::Section::StockPricing;
        app.general_settings.walking_tab = true;
        app.general_settings.finishing_tab = true;
        app.general_settings.catalog.products_tab = true;
        app.general_settings.catalog.search = ["Oak".into(), "Stain".into()];
        app.general_settings.catalog.selected = [Some(benchup_core::MaterialId::new_v4()), None];
        app.general_settings.orbit_speed = 2.;
        app.general_settings.pan_speed = 0.5;
        app.general_settings.zoom_speed = 3.;
        app.general_settings.reverse_zoom = true;
        app.general_settings.default_units.length = LengthUnit::Inches;
        app.general_settings.default_units.length_format = benchup_core::LengthFormat::Fractional;
        app.general_settings.default_units.fraction_denominator = 64;
        app.general_settings.tool_keys.swap(1, 2);
        app.general_settings.stock.currency = "CAD".into();
        app.general_settings.stock.units = LengthUnit::Inches;
        app.general_settings.stock.wood.push(stock_settings::Stock {
            id: benchup_core::MaterialId::new_v4(),
            name: "Pine board".into(),
            thickness_mm: 19.,
            width_mm: 89.,
            length_mm: 2438.4,
            price: 8.25,
            wood_type: Default::default(),
            appearance_color: None,
            dimension_locks: Default::default(),
        });
        set_section_open(&ctx, "settings/stock/wood", false);
        app.doc.display.grid_auto_size = false;
        app.doc.display.grid_spacing = 0.0254;
        app.doc.display.grid_infinite = false;
        app.doc.display.grid_max_length = 30.48;
        app.doc.display.axis_colors = [[1, 2, 3], [4, 5, 6], [7, 8, 9]];
        app.doc.display.inference_color = [10, 11, 12];
        app.doc.display.midpoint_color = [13, 14, 15];
        let expected = app.current_inspector_preferences(&ctx);
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());
        let restored_ctx = egui::Context::default();
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert_eq!(
            restored.current_inspector_preferences(&restored_ctx),
            expected
        );
        restored.new_model(&restored_ctx);
        assert_eq!(
            restored.doc.display.units,
            restored.general_settings.default_units
        );
        let mut opened = Document::default();
        opened.display.units.length = LengthUnit::Millimeters;
        restored.replace_project(opened, None, &restored_ctx);
        assert_eq!(restored.doc.display.units.length, LengthUnit::Millimeters);
        assert_eq!(
            restored.general_settings.default_units.length,
            LengthUnit::Inches
        );
    }

    #[test]
    fn first_launch_language_is_saved_without_a_model_edit_and_not_redetected() {
        for language in ["en_US", "zh_CN", "pt_BR", "vi_VN", "es_419"] {
            let ctx = egui::Context::default();
            let mut storage = SavedPreferences::default();
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.restore_inspector_preferences_with_language(&ctx, Some(&storage), || language);
            assert_eq!(app.general_settings.language, language);

            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let saved: InspectorPreferences = crate::identity::preference_value(&storage, PREFERENCE_KEY).unwrap();
            assert_eq!(saved.general.language, language);
            assert_eq!(storage.get_string("benchup.startup-language.v1").as_deref(), Some(language));

            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences_with_language(
                &egui::Context::default(),
                Some(&storage),
                || panic!("Saved language must take precedence over browser/OS language"),
            );
            assert_eq!(restored.general_settings.language, language);
        }
        benchup_core::i18n::set_language("en");
    }

    #[test]
    fn existing_preferences_keep_legacy_language_defaults_without_detection() {
        for key in [PREFERENCE_KEY, "ketchup.inspector.v1"] {
            let mut storage = SavedPreferences::default();
            let saved: InspectorPreferences =
                serde_json::from_str(r#"{"general":{"orbit_speed":2.0}}"#).unwrap();
            eframe::set_value(&mut storage, key, &saved);
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.restore_inspector_preferences_with_language(
                &egui::Context::default(),
                Some(&storage),
                || panic!("Existing preferences must not trigger language detection"),
            );
            assert_eq!(app.general_settings.language, "en_US");
            assert_eq!(app.general_settings.orbit_speed, 2.0);
        }
    }

    #[test]
    fn language_defaults_and_saves_without_a_model_edit() {
        let mut saved: InspectorPreferences =
            serde_json::from_str(r#"{"general":{"orbit_speed":2.0}}"#).unwrap();
        assert_eq!(saved.general.language, "en_US");
        saved.general.language = "unsupported".into();

        let mut storage = SavedPreferences::default();
        eframe::set_value(&mut storage, PREFERENCE_KEY, &saved);
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(app.general_settings.language, "en_US");
        assert_eq!(app.general_settings.orbit_speed, 2.);

        app.general_settings.language = "zh_CN".into();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());

        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        let saved: InspectorPreferences = crate::identity::preference_value(&storage, PREFERENCE_KEY).unwrap();
        assert_eq!(saved.general.language, "zh_CN");
        assert_eq!(storage.get_string("benchup.startup-language.v1").as_deref(), Some("zh_CN"));
        assert_eq!(restored.general_settings.language, "zh_CN");
        assert_eq!(OrbitOrigin::VisibleModel.label(), "可见模型中心");
        assert_eq!(OrbitOrigin::Focused.label(), "聚焦");
        assert_eq!(serde_json::to_string(&OrbitOrigin::Selection).unwrap(), "\"Selection\"");
        benchup_core::i18n::set_language("en");
        assert_eq!(OrbitOrigin::VisibleModel.label(), "Visible model center");
    }

    #[test]
    fn middle_mouse_mapping_defaults_and_saves_without_a_model_edit() {
        for json in ["{}", r#"{"general":{"pan_speed":2.0}}"#] {
            let old: InspectorPreferences = serde_json::from_str(json).unwrap();
            assert!(!old.general.middle_mouse_pan);
        }

        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = SavedPreferences::default();
        for pan in [true, false] {
            app.general_settings.middle_mouse_pan = pan;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());

            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.general_settings.middle_mouse_pan, pan);
            restored.replace_project(Document::default(), None, &ctx);
            assert_eq!(restored.general_settings.middle_mouse_pan, pan);
        }
    }

    #[test]
    fn navigation_type_defaults_without_changing_legacy_device_settings() {
        let old: InspectorPreferences = serde_json::from_str(
            r#"{"general":{"orbit_speed":2.0,"pan_speed":0.5,"zoom_speed":3.0,"space_mouse":{"orbit_speed":0.4,"pan_speed":2.5,"zoom_speed":1.5}}}"#,
        ).unwrap();
        assert_eq!(
            old.general.navigation_type,
            settings::NavigationType::MouseTrackpad
        );
        assert_eq!(
            (
                old.general.orbit_speed,
                old.general.pan_speed,
                old.general.zoom_speed
            ),
            (2., 0.5, 3.)
        );
        assert_eq!(
            (
                old.general.space_mouse.orbit_speed,
                old.general.space_mouse.pan_speed,
                old.general.space_mouse.zoom_speed
            ),
            (0.4, 2.5, 1.5)
        );
        let defaults: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(!old.general.trackpad_gestures);
        assert!(!defaults.general.trackpad_gestures);
        assert_eq!(
            defaults.general.navigation_type,
            settings::NavigationType::MouseTrackpad
        );
    }

    #[test]
    fn mouse_inversions_default_and_preserve_saved_reverse_zoom() {
        for json in ["{}", r#"{"general":{"reverse_zoom":true}}"#] {
            let old: InspectorPreferences = serde_json::from_str(json).unwrap();
            assert!(!old.general.invert_orbit);
            assert!(!old.general.invert_pan);
            assert_eq!(old.general.reverse_zoom, json != "{}");
            assert!(!old.general.space_mouse.invert_orbit);
            assert!(!old.general.space_mouse.invert_pan);
            assert!(!old.general.space_mouse.invert_zoom);
        }
    }

    #[test]
    fn navigation_type_and_both_device_values_save_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = SavedPreferences::default();
        app.general_settings.orbit_speed = 2.;
        app.general_settings.pan_speed = 0.5;
        app.general_settings.zoom_speed = 3.;
        app.general_settings.reverse_zoom = true;
        app.general_settings.invert_orbit = true;
        app.general_settings.invert_pan = false;
        app.general_settings.space_mouse = space_mouse::Settings {
            orbit_speed: 0.4,
            pan_speed: 2.5,
            zoom_speed: 1.5,
            invert_orbit: false,
            invert_pan: true,
            invert_zoom: false,
            ..Default::default()
        };
        for kind in [
            settings::NavigationType::SpaceMouse,
            settings::NavigationType::MouseTrackpad,
        ] {
            app.general_settings.navigation_type = kind;
            app.general_settings.trackpad_gestures = kind == settings::NavigationType::SpaceMouse;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.general_settings, app.general_settings);
            restored.replace_project(Document::default(), None, &ctx);
            assert_eq!(restored.general_settings, app.general_settings);
        }
    }

    #[test]
    fn space_mouse_settings_default_and_save_without_a_model_edit() {
        let old: InspectorPreferences = serde_json::from_str(r#"{"general":{"orbit_speed":2.0}}"#).unwrap();
        assert_eq!(old.general.space_mouse, space_mouse::Settings::default());
        assert!(old.general.space_mouse.enabled);

        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = SavedPreferences::default();
        app.general_settings.space_mouse = space_mouse::Settings {
            enabled: false,
            orbit_speed: 2.5,
            invert_zoom: true,
            ..Default::default()
        };
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());

        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.general_settings.space_mouse, app.general_settings.space_mouse);
    }

    #[test]
    fn currency_changes_save_immediately_and_apply_after_switching_projects() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = SavedPreferences::default();
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(old.general.stock.currency, currency::DEFAULT);

        for code in ["CAD", "EUR", "JPY", "TZS"] {
            app.general_settings.stock.currency = code.into();
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());

            let restored_ctx = egui::Context::default();
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
            assert_eq!(restored.general_settings.stock.currency, code);
            restored.replace_project(Document::default(), None, &restored_ctx);
            assert_eq!(restored.general_settings.stock.currency, code);
            assert!(!restored.project.modified);
        }
    }

    #[test]
    fn live_catalog_edits_persist_without_a_project_edit() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let (ok, result) = app.run_agent_request("run_batch", &serde_json::json!({"calls": [
            {"tool": "set_stock_price", "arguments": {
                "name": "Oak", "thickness_mm": 18, "width_mm": 40, "length_mm": 2500,
                "price_per_piece": 5.6, "currency": "EUR"
            }},
            {"tool": "set_finish_product", "arguments": {
                "name": "Oil", "finish_type": "Oil", "price_per_container": 15,
                "coverage_m2_per_container": 10
            }}
        ]}), &ctx);
        assert!(ok, "{result}");
        assert!(!app.project.modified);
        assert!(app.doc.model.stock_materials.is_empty());
        assert_eq!(app.doc.history.position(), 0);
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);

        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.general_settings.stock, app.general_settings.stock);
    }

    #[test]
    fn currency_search_saves_immediately_and_restores_without_model_edits() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = SavedPreferences::default();
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(old.general.stock.currency_filter.is_empty());

        for query in ["Canadian", "JPY", ""] {
            app.general_settings.stock.currency_filter = query.into();
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());

            let restored_ctx = egui::Context::default();
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
            assert_eq!(restored.general_settings.stock.currency_filter, query);
            assert_eq!(restored.general_settings.stock.currency, currency::DEFAULT);
            restored.replace_project(Document::default(), None, &restored_ctx);
            assert_eq!(restored.general_settings.stock.currency_filter, query);
            assert!(!restored.project.modified);
        }
    }

    #[test]
    fn wood_types_and_searches_save_immediately_without_model_edits() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let model = app.doc.model.clone();
        let mut storage = SavedPreferences::default();
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(old.wood_type_filters.is_empty());
        let stock = stock_settings::Stock::default();
        let id = stock.id;
        let key = format!("settings/stock/wood/{id}/type");
        app.general_settings.stock.wood.push(stock);
        for (kind, query) in [
            (stock_settings::WoodType::Plywood, "ply"),
            (stock_settings::WoodType::Mdf, "MDF"),
            (stock_settings::WoodType::Unspecified, ""),
        ] {
            app.general_settings.stock.wood[0].wood_type = kind;
            app.wood_type_filters.insert(key.clone(), query.into());
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert_eq!(app.doc.model, model);
            assert!(!app.project.modified);
            let restored_ctx = egui::Context::default();
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
            assert_eq!(restored.general_settings.stock.wood[0].wood_type, kind);
            assert_eq!(restored.wood_type_filters[&key], query);
            restored.replace_project(Document::default(), None, &restored_ctx);
            assert_eq!(restored.general_settings.stock.wood[0].wood_type, kind);
            assert_eq!(restored.wood_type_filters[&key], query);
            assert!(restored.doc.model.stock_materials.is_empty());
        }
    }

    #[test]
    fn stock_material_search_saves_immediately_without_model_edits() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let model = app.doc.model.clone();
        let mut storage = SavedPreferences::default();
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(old.stock_material_filter.is_empty());

        for query in ["Oak 19", "project material", ""] {
            app.stock_material_filter = query.into();
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert_eq!(app.doc.model, model);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());

            let restored_ctx = egui::Context::default();
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
            assert_eq!(restored.stock_material_filter, query);
            restored.replace_project(Document::default(), None, &restored_ctx);
            assert_eq!(restored.stock_material_filter, query);
            assert!(restored.doc.model.stock_materials.is_empty());
            assert!(!restored.project.modified);
        }
    }

    #[test]
    fn legacy_currency_upgrade_is_saved_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut old = InspectorPreferences::default();
        old.general.stock.currency = "$".into();
        let mut storage = SavedPreferences::default();
        eframe::set_value(&mut storage, PREFERENCE_KEY, &old);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(app.general_settings.stock.currency, "USD");
        storage.flushed = false;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.general_settings.stock.currency, "USD");
    }

    #[test]
    fn finishing_products_and_disclosure_save_immediately_without_model_edits() {
        use finish_settings::{ContainerUnit, Finish, FinishType};

        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.general_settings.section = settings::Section::StockPricing;
        app.general_settings.stock.finishes = vec![
            Finish {
                name: "Pre-stain conditioner".into(),
                finish_type: FinishType::PreStain,
                container_size: 946.,
                container_unit: ContainerUnit::Milliliters,
                price: 18.75,
                ..Default::default()
            },
            Finish {
                name: "Clear varnish".into(),
                finish_type: FinishType::Varnish,
                container_size: 1.,
                container_unit: ContainerUnit::UsQuarts,
                price: 25.50,
                ..Default::default()
            },
        ];
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);

        // Editing existing products and closing the section are preferences,
        // so neither operation needs a document edit to be written to storage.
        app.general_settings.stock.finishes[1].finish_type = FinishType::Paint;
        app.general_settings.stock.finishes[1].name = "White paint".into();
        app.general_settings.stock.finishes[1].price = 30.;
        app.general_settings.stock.finishes[1].coverage_m2_per_container = Some(12.5);
        app.general_settings.stock.finishes[0].appearance.strength = Some(38);
        app.general_settings.stock.finishes[1].appearance.tint = Some([237, 230, 215]);
        app.general_settings.stock.finishes[1].appearance.sheen =
            Some(benchup_core::surface_treatment::Sheen::Satin);
        app.time_estimates.varnish.appearance.sheen =
            Some(benchup_core::surface_treatment::Sheen::Matte);
        set_section_open(&ctx, "settings/stock/finishes", false);
        storage.flushed = false;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());

        let restored_ctx = egui::Context::default();
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert_eq!(restored.general_settings, app.general_settings);
        assert_eq!(restored.time_estimates, app.time_estimates);
        let _ = restored_ctx.run_test_ui(Default::default(), |ui| {
            assert_eq!(
                restored_header_open(ui, "settings/stock/finishes", true),
                Some(false)
            );
        });

        // Catalog edits and section expansion also survive a different project.
        restored.replace_project(Document::default(), None, &restored_ctx);
        assert_eq!(
            restored.general_settings.stock.finishes,
            app.general_settings.stock.finishes
        );
        assert!(restored.doc.model.stock_materials.is_empty());
        restored.general_settings.stock.finishes.remove(0);
        set_section_open(&restored_ctx, "settings/stock/finishes", true);
        storage.flushed = false;
        restored.persist_inspector_changes(&restored_ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!restored.project.modified);
        let final_ctx = egui::Context::default();
        app.restore_inspector_preferences(&final_ctx, Some(&storage));
        assert_eq!(
            app.general_settings.stock.finishes,
            restored.general_settings.stock.finishes
        );
        let _ = final_ctx.run_test_ui(Default::default(), |ui| {
            assert_eq!(
                restored_header_open(ui, "settings/stock/finishes", false),
                Some(true)
            );
        });
    }

    #[test]
    fn material_project_usage_persists_across_restarts() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let stock = stock_settings::Stock::default();
        let id = stock.id;
        app.general_settings.stock.wood.push(stock);
        let edge = app.doc.model.add_edge(DVec3::ZERO, DVec3::X).unwrap();
        let object = app
            .doc
            .model
            .make_object(&BTreeSet::from([edge]), false, "Board")
            .unwrap();
        app.doc
            .model
            .objects
            .get_mut(&object)
            .unwrap()
            .stock_material_id = Some(id);
        app.doc.name = "Desk".into();
        app.project.path = Some("desk.bup".into());
        app.sync_stock_materials(&ctx);
        let project_id = app.doc.project_id;
        app.project.path = Some("desk-copy.bup".into());
        app.sync_stock_materials(&ctx);
        assert_eq!(
            app.general_settings.stock.projects.len(),
            2,
            "Save As retains the original file's last-known usage"
        );
        assert_eq!(app.doc.project_id, project_id);
        app.replace_project(Document::default(), None, &ctx);
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(
            restored.general_settings.stock.projects,
            app.general_settings.stock.projects
        );
        assert!(
            restored
                .general_settings
                .stock
                .projects
                .values()
                .all(|usage| usage.materials.get(&id) == Some(&1))
        );
    }

    #[test]
    fn old_catalog_ids_are_saved_immediately_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut old = InspectorPreferences::default();
        old.general.stock.wood.push(stock_settings::Stock {
            id: benchup_core::MaterialId::nil(),
            ..Default::default()
        });
        let mut storage = SavedPreferences::default();
        eframe::set_value(&mut storage, PREFERENCE_KEY, &old);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&ctx, Some(&storage));
        let id = app.general_settings.stock.wood[0].id;
        assert!(!id.is_nil());
        storage.flushed = false;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.general_settings.stock.wood[0].id, id);
    }

    #[test]
    fn removing_stock_persists_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = SavedPreferences::default();
        app.general_settings
            .stock
            .wood
            .push(stock_settings::Stock::default());
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        app.general_settings.stock.wood.clear();
        storage.flushed = false;
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert!(restored.general_settings.stock.wood.is_empty());
    }

    #[test]
    fn older_general_preferences_keep_defaults() {
        let preferences: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(preferences.general, settings::GeneralSettings::default());
    }

    #[test]
    fn orbit_origin_defaults_and_saves_without_model_edit() {
        let legacy: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy.orbit_origin, OrbitOrigin::VisibleModel);
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        for origin in OrbitOrigin::ALL.into_iter().rev() {
            storage.flushed = false;
            app.orbit_origin = origin;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.orbit_origin, origin);
        }
    }

    #[test]
    fn move_wireframe_defaults_off_and_persists_without_model_edit() {
        let legacy: DisplaySettings = serde_json::from_str("{}").unwrap();
        assert!(!legacy.move_wireframe);
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        assert!(!app.doc.display.move_wireframe);
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        for enabled in [true, false] {
            storage.flushed = false;
            app.doc.display.move_wireframe = enabled;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            let restored_ctx = egui::Context::default();
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
            assert_eq!(restored.doc.display.move_wireframe, enabled);
        }
    }

    #[test]
    fn environment_mode_defaults_to_plain_and_persists_without_model_edit() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = SavedPreferences::default();
        storage.set_string(
            PREFERENCE_KEY,
            "(display:Some((sky:false,ground:true)))".into(),
        );
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert!(!app.doc.display.environment_horizon);
        assert!(!app.doc.display.sky);
        for horizon in [true, false] {
            storage.flushed = false;
            app.doc.display.environment_horizon = horizon;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());

            let restored_ctx = egui::Context::default();
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
            assert_eq!(restored.doc.display.environment_horizon, horizon);
            let mut other = Document::default();
            other.display.environment_horizon = !horizon;
            restored.replace_project(other, None, &restored_ctx);
            assert_eq!(restored.doc.display.environment_horizon, horizon);
        }
    }

    #[test]
    fn tool_tooltip_preference_defaults_on_and_survives_reload_and_project_switch() {
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        storage.set_string(PREFERENCE_KEY, "(display:Some((axes:false)))".into());
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert!(!app.doc.display.axes);
        assert!(app.doc.display.tool_tooltips);

        for enabled in [false, true] {
            storage.flushed = false;
            app.doc.display.tool_tooltips = enabled;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());

            let restored_ctx = egui::Context::default();
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
            assert_eq!(restored.doc.display.tool_tooltips, enabled);
            let mut other = Document::default();
            other.display.tool_tooltips = !enabled;
            restored.replace_project(other, None, &restored_ctx);
            assert_eq!(restored.doc.display.tool_tooltips, enabled);
        }
    }

    #[test]
    fn sidebar_preferences_save_immediately_and_restore_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let legacy: InspectorPreferences = serde_json::from_str(r#"{"joinery":{}}"#).unwrap();
        assert!(!legacy.joinery.create_overlap);
        app.joinery.create_overlap = true;
        app.inspector = false;
        app.inspector_width = 420.;
        app.component_filter = "Cabinet".into();
        app.paint_color = [12, 34, 56];
        let mut display = serde_json::to_value(DisplaySettings::default()).unwrap();
        // Exercise every toggle, including fields added to DisplaySettings later.
        for value in display.as_object_mut().unwrap().values_mut() {
            if let Some(enabled) = value.as_bool() {
                *value = serde_json::Value::Bool(!enabled);
            }
        }
        app.doc.display = serde_json::from_value(display).unwrap();
        app.doc.display.face_style = FaceStyle::Wireframe;
        app.doc.display.profile_width = 7.;
        app.doc.display.sun_angle = 280.;
        app.doc.display.sky_color = [3, 4, 5];
        app.doc.camera.projection = Projection::Parallel;
        app.doc.camera.fov = 65_f64.to_radians();
        app.doc
            .camera
            .set_standard_view(benchup_core::StandardView::Bottom);
        for (key, open) in [
            ("display", false),
            ("fog", true),
            ("view", false),
            ("view_camera", true),
            ("outliner_object/42", true),
        ] {
            let id = egui::Id::unique(key);
            let mut state =
                egui::collapsing_header::CollapsingState::load_with_default_open(&ctx, id, false);
            state.set_open(open);
            state.store(&ctx);
            remember_section(&ctx, id, key);
        }
        let expected = app.current_inspector_preferences(&ctx);
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());

        let refreshed_ctx = egui::Context::default();
        let mut refreshed = BenchUpApp::with_document(Document::default(), None, true);
        refreshed.restore_inspector_preferences(&refreshed_ctx, Some(&storage));
        assert_eq!(
            refreshed.current_inspector_preferences(&refreshed_ctx),
            expected
        );
        assert!(!refreshed.project.modified);

        storage.flushed = false;
        refreshed.persist_inspector_changes(&refreshed_ctx, Some(&mut storage), false);
        assert!(
            !storage.flushed,
            "unchanged preferences must not write every frame"
        );
    }

    #[test]
    fn release_notes_read_marker_round_trips_with_reference_volume_catalogs_in_ron() {
        for count in [0, 1, 2] {
            let ctx = egui::Context::default();
            let mut app = BenchUpApp::with_document(Document::default(), None, true);
            app.general_settings.volume.entries.clear();
            app.general_settings.volume.selected = None;
            for _ in 0..count {
                app.general_settings.volume.add_entry();
            }
            app.release_notes.last_seen_version = Some(app.release_notes.latest_version().into());
            let expected = app.general_settings.volume.clone();
            let mut storage = SavedPreferences::default();
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            assert!(eframe::get_value::<InspectorPreferences>(&storage, PREFERENCE_KEY).is_some());

            // Reload repeatedly without editing a model or waiting for autosave.
            for _ in 0..2 {
                let ctx = egui::Context::default();
                let mut restored = BenchUpApp::with_document(Document::default(), None, true);
                restored.restore_inspector_preferences(&ctx, Some(&storage));
                assert_eq!(restored.general_settings.volume, expected);
                restored.release_notes.open_if_unread();
                assert!(!restored.release_notes.open);
                assert!(!restored.release_notes.has_unread());
                restored.persist_inspector_changes(&ctx, Some(&mut storage), false);
                assert!(storage.get_string("benchup.inspector.unreadable-backup.v1").is_none());
            }
        }
    }

    #[test]
    fn legacy_reference_volume_preferences_restore_from_ron() {
        let mut storage = SavedPreferences::default();
        storage.set_string(PREFERENCE_KEY, "(general:(volume:(visible:true,size_m:(1.0,2.0,3.0))))".into());
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert!(app.general_settings.volume.visible);
        assert_eq!(app.general_settings.volume.entries.len(), 1);
        assert_eq!(app.general_settings.volume.entries[0].size_m, [1., 2., 3.]);
    }

    #[test]
    fn viewed_release_notes_save_immediately_and_restore_for_other_projects() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = SavedPreferences::default();
        // Establish saved preferences first, so only the read state changes.
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        storage.flushed = false;
        assert!(app.release_notes.has_unread());
        app.release_notes.open_if_unread();
        assert!(app.release_notes.open);
        let _ = ctx.run_test_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 700.))),
                ..Default::default()
            },
            |_| app.release_notes.show(&ctx),
        );
        assert!(!app.release_notes.has_unread());
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());

        let mut other_doc = Document::default();
        other_doc.name = "Another project".into();
        let mut refreshed = BenchUpApp::with_document(other_doc, None, true);
        let refreshed_ctx = egui::Context::default();
        refreshed.restore_inspector_preferences(&refreshed_ctx, Some(&storage));
        refreshed.release_notes.open_if_unread();
        assert!(!refreshed.release_notes.has_unread());
        assert!(!refreshed.release_notes.open);
        assert_eq!(refreshed.doc.name, "Another project");
        storage.flushed = false;
        refreshed.persist_inspector_changes(&refreshed_ctx, Some(&mut storage), false);
        assert!(!storage.flushed);

        // An older saved read version must allow the next release to open.
        let mut older = refreshed.current_inspector_preferences(&refreshed_ctx);
        older.last_seen_release_notes = Some("0.0.0".into());
        eframe::set_value(&mut storage, PREFERENCE_KEY, &older);
        let mut updated = BenchUpApp::with_document(Document::default(), None, true);
        updated.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        updated.release_notes.open_if_unread();
        assert!(updated.release_notes.open);
        assert!(updated.release_notes.has_unread());
    }

    #[test]
    fn bulk_expansion_overrides_existing_headers_and_restores_after_immediate_save() {
        fn render(ctx: &egui::Context, moved: bool) -> (bool, bool) {
            let mut visible = (false, false);
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                ui.push_id(if moved { "floating" } else { "docked" }, |ui| {
                    let id = ui.make_persistent_id(("outliner_object", 42_u64));
                    restore_section(ctx, id, "outliner_object/42", false);
                    let state = egui::collapsing_header::CollapsingState::load(ctx, id).unwrap();
                    visible.0 = state.is_open();
                    remember_section(ctx, id, "outliner_object/42");
                    let key = "outliner_geometry/Some(42)";
                    let open = restored_header_open(ui, key, false);
                    let header = egui::CollapsingHeader::new("Geometry (1)")
                        .id_salt(("outliner_geometry", Some(42_u64)))
                        .open(open)
                        .show(ui, |ui| {
                            visible.1 = true;
                            ui.text_label("Edge");
                        });
                    remember_section(ctx, header.header_response.id, key);
                });
            });
            visible
        }

        let ctx = egui::Context::default();
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
        assert_eq!(render(&ctx, false), (false, false));
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = SavedPreferences::default();
        for open in [true, false] {
            for key in ["outliner_object/42", "outliner_geometry/Some(42)"] {
                set_section_open(&ctx, key, open);
            }
            // Save before another render, just as an immediate reload would.
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert_eq!(render(&ctx, false), (open, open));
            assert_eq!(render(&ctx, false), (open, open));

            let refreshed_ctx = egui::Context::default();
            refreshed_ctx.style_mut_of(refreshed_ctx.theme(), |style| style.animation_time = 0.);
            let mut refreshed = BenchUpApp::with_document(Document::default(), None, true);
            refreshed.restore_inspector_preferences(&refreshed_ctx, Some(&storage));
            assert_eq!(render(&refreshed_ctx, true), (open, open));
            assert!(!refreshed.project.modified);
        }
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());
    }

    #[test]
    fn missing_corrupt_or_invalid_preferences_preserve_document_display() {
        let ctx = egui::Context::default();
        let mut doc = Document::default();
        doc.display.axes = false;
        let mut app = BenchUpApp::with_document(doc.clone(), None, true);
        app.restore_inspector_preferences(&ctx, None);
        assert_eq!(app.doc.display, doc.display);
        let mut storage = SavedPreferences::default();
        storage.set_string(PREFERENCE_KEY, "corrupt preferences".into());
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(app.doc.display, doc.display);
        assert!(app.inspector);
        assert_eq!(app.inspector_width, 300.);

        let mut preferences = InspectorPreferences::default();
        let mut display = DisplaySettings::default();
        display.fog_end = display.fog_start;
        preferences.display = Some(display);
        preferences.width = -20.;
        eframe::set_value(&mut storage, PREFERENCE_KEY, &preferences);
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(app.doc.display, doc.display);
        assert_eq!(app.inspector_width, 260.);

        let older: InspectorPreferences =
            serde_json::from_str(r#"{"display":{"axes":false}}"#).unwrap();
        assert!(older.visible);
        assert!(older.sections.is_empty());
        assert!(older.camera.is_none());
        assert!(older.last_seen_release_notes.is_none());
        let display = older.display.unwrap();
        assert!(!display.axes);
        assert_eq!(display.sky, DisplaySettings::default().sky);
        assert!(display.valid());
    }

    #[test]
    fn time_estimate_controls_save_immediately_and_restore_without_a_model_edit() {
        use benchup_core::joinery::JointKind;

        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let model = app.doc.model.clone();
        app.general_settings.section = settings::Section::SurfaceTreatment;
        app.general_settings.stock.finishes =
            (0..3).map(|_| finish_settings::Finish::default()).collect();
        for (i, step) in app.time_estimates.sanding.iter_mut().enumerate() {
            step.enabled = i % 2 == 0;
            step.minutes_per_m2 = 7. + i as f64;
        }
        app.time_estimates.sanding_after_varnish = vec![false, true, false, true, false, true];
        app.estimate_quote = true;
        app.quote_options = serde_json::from_str(r#"{"image":false,"single":true}"#).unwrap();
        app.estimate_pricing = serde_json::from_str(r#"{"hourly":42.0,"markup":20.0,"vat":5.0,"rounding":10}"#).unwrap();
        app.estimate_operation_allowances = serde_json::from_str(
            r#"{"cutting_minutes":[9,8,5],"cutting_supplies":[1.5,0,0],"joint_supplies":{"Dovetail":0.25},"router_supplies":{"Chamfer":0.4}}"#,
        ).unwrap();
        app.estimate_category = time_estimates::BreakdownCategory::Router;
        app.general_settings.stock.currency = "EUR".into();
        app.router_rates = time_estimates::RouterRates { setup_minutes: 3.5, minutes_per_meter: 2.25 };
        app.joinery_rates.set_minutes(JointKind::Dovetail, 31.5);
        app.joinery_rates.set_minutes(JointKind::Rabbet, 0.);
        for kind in [JointKind::Screw, JointKind::Dowel, JointKind::PocketScrew, JointKind::Biscuit, JointKind::Domino, JointKind::Groove, JointKind::LooseTongue] {
            app.joinery_rates.set_minutes(kind, 6.5);
        }
        for (step, product) in [
            &mut app.time_estimates.pre_stain,
            &mut app.time_estimates.stain,
            &mut app.time_estimates.varnish,
        ]
        .into_iter()
        .zip(&app.general_settings.stock.finishes)
        {
            step.enabled = true;
            step.product_id = Some(product.id);
            step.minutes_per_m2 = 12.5;
            step.coats = 2;
            step.drying_hours = 3.25;
            step.final_drying_hours = Some(12.5);
        }
        set_section_open(&ctx, "time_cost_estimates", false);
        let subsections = [
            ("settings/treatment/sanding", false),
            ("entity/treatment/sanding", true),
            ("settings/treatment/finishing", true),
            ("entity/treatment/finishing", false),
            ("time_estimates_pre_stain", false),
            ("time_estimates_stain", true),
            ("time_estimates_varnish", false),
            ("time_estimates_material_cost", true),
            (time_estimates::JOINERY_SECTION_KEY, false),
            (time_estimates::ROUTER_SECTION_KEY, true),
        ];
        for (key, open) in subsections {
            set_section_open(&ctx, key, open);
        }
        app.inspector_order.rotate_right(1);
        app.inspector_layout = InspectorLayout::right_only(&app.inspector_order);
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert_eq!(app.doc.model, model);
        let restored_ctx = egui::Context::default();
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert_eq!(restored.time_estimates, app.time_estimates);
        assert!(restored.estimate_quote);
        assert_eq!(restored.quote_options, app.quote_options);
        assert_eq!(restored.estimate_pricing, app.estimate_pricing);
        assert_eq!(restored.estimate_operation_allowances, app.estimate_operation_allowances);
        assert_eq!(restored.estimate_category, app.estimate_category);
        assert_eq!(restored.general_settings.stock.currency, "EUR");
        assert_eq!(restored.router_rates, app.router_rates);
        assert_eq!(restored.joinery_rates.minutes(JointKind::Dovetail), 31.5);
        assert_eq!(restored.joinery_rates.minutes(JointKind::Rabbet), 0.);
        assert_eq!(restored.joinery_rates.minutes(JointKind::HalfLap), 8.);
        for kind in [JointKind::Screw, JointKind::Dowel, JointKind::PocketScrew, JointKind::Biscuit, JointKind::Domino, JointKind::Groove, JointKind::LooseTongue] {
            assert_eq!(restored.joinery_rates.minutes(kind), 6.5);
        }
        assert_eq!(
            restored.general_settings.stock.finishes,
            app.general_settings.stock.finishes
        );
        assert_eq!(
            restored.general_settings.section,
            settings::Section::SurfaceTreatment
        );
        assert_eq!(restored.inspector_order, app.inspector_order);
        assert!(restored.selected.is_empty());
        assert!(!restored.project.modified);
        let _ = restored_ctx.run_test_ui(egui::RawInput::default(), |ui| {
            ui.push_id("floating_estimator", |ui| {
                assert_eq!(
                    restored_header_open(ui, "time_cost_estimates", true),
                    Some(false)
                );
                for (key, open) in subsections {
                    assert_eq!(restored_header_open(ui, key, false), Some(open), "{key}");
                }
            });
        });
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(old.time_estimates, time_estimates::Settings::default());
        assert!(!old.estimate_quote);
        assert_eq!(old.estimate_pricing, Default::default());
        assert_eq!(old.estimate_operation_allowances, Default::default());
        assert_eq!(old.estimate_category, time_estimates::BreakdownCategory::Materials);
        assert_eq!(old.router_rates, time_estimates::RouterRates::default());
        assert_eq!(
            JointKind::ALL.map(|kind| old.joinery_rates.minutes(kind)),
            [15., 8., 8., 5., 25., 15., 5., 5., 5., 8., 5., 5., 5.],
        );
    }

    #[test]
    fn finishing_product_searches_save_immediately_without_model_edits() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let model = app.doc.model.clone();
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(old.finish_product_filters.is_empty());
        for key in [
            "settings/treatment/pre_stain",
            "settings/treatment/stain",
            "settings/treatment/varnish",
            "entity/treatment/pre_stain",
            "entity/treatment/stain",
            "entity/treatment/varnish",
        ] {
            app.finish_product_filters
                .insert(key.into(), format!("Search for {key}"));
        }
        let mut storage = SavedPreferences::default();
        for query in ["oak stain", ""] {
            app.finish_product_filters
                .insert("entity/treatment/stain".into(), query.into());
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert_eq!(app.doc.model, model);
            assert!(!app.project.modified);
            assert!(app.dirty_since.is_none());
            let restored_ctx = egui::Context::default();
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
            assert_eq!(restored.finish_product_filters, app.finish_product_filters);
            restored.replace_project(Document::default(), None, &restored_ctx);
            assert_eq!(restored.finish_product_filters, app.finish_product_filters);
            assert!(!restored.project.modified);
        }
    }

    #[test]
    fn expanded_estimate_panels_render_all_finish_grids_without_id_clashes() {
        fn collect_text(shape: &egui::Shape, labels: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(text) => labels.push(text.galley.job.text.clone()),
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        collect_text(shape, labels);
                    }
                }
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
        ctx.options_mut(|options| options.warn_on_id_clash = true);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.time_estimates.pre_stain.enabled = true;
        app.time_estimates.stain.enabled = true;
        app.time_estimates.varnish.enabled = true;
        for key in [
            "settings/treatment/sanding",
            "settings/treatment/finishing",
            "settings/treatment/pre_stain",
            "settings/treatment/stain",
            "settings/treatment/varnish",
        ] {
            set_section_open(&ctx, key, true);
        }
        for mut finishing in [false, true] {
            for frame in 0..3 {
                let output = ctx.run_test_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600., 4000.))),
                        time: Some(frame as f64 / 60.),
                        ..Default::default()
                    },
                    |ui| {
                        ui.set_max_width(600.);
                        time_estimates::treatment_controls(
                            ui,
                            &mut app.time_estimates,
                            &app.general_settings.stock.finishes,
                            &mut app.finish_product_filters,
                            &mut finishing,
                        );
                    },
                );
                let mut labels = Vec::new();
                for clipped in &output.shapes {
                    collect_text(&clipped.shape, &mut labels);
                }
                assert_eq!(
                    labels
                        .iter()
                        .filter(|text| text.as_str() == "Minutes / m²")
                        .count(),
                    if finishing { 3 } else { 1 }
                );
                assert!(
                    !labels.iter().any(|text| {
                        text.contains("Grid ID") || text.contains("use of widget ID")
                    }),
                    "{labels:?}"
                );
            }
        }
    }

    #[test]
    fn estimator_appends_to_previously_complete_orders() {
        let previous = vec![
            InspectorSection::View,
            InspectorSection::Units,
            InspectorSection::Display,
            InspectorSection::Tags,
            InspectorSection::Components,
            InspectorSection::EntityInfo,
            InspectorSection::Outliner,
        ];
        let mut storage = SavedPreferences::default();
        eframe::set_value(&mut storage, ORDER_PREFERENCE_KEY, &previous);
        let restored = restore_order(Some(&storage));
        assert_eq!(restored, [
            InspectorSection::EntityInfo,
            InspectorSection::Outliner,
            InspectorSection::Materials,
            InspectorSection::TimeCostEstimates,
            InspectorSection::History,
            InspectorSection::Router,
            InspectorSection::Joints,
            InspectorSection::MaterialEstimate,
        ]);
    }

    #[test]
    fn original_fixed_array_order_migrates_without_losing_layout() {
        let original = [
            InspectorSection::Tags,
            InspectorSection::Display,
            InspectorSection::Outliner,
            InspectorSection::EntityInfo,
            InspectorSection::Components,
        ];
        let expected = [
            InspectorSection::Outliner,
            InspectorSection::EntityInfo,
            InspectorSection::Materials,
            InspectorSection::TimeCostEstimates,
            InspectorSection::History,
            InspectorSection::Router,
            InspectorSection::Joints,
            InspectorSection::MaterialEstimate,
        ];
        let mut storage = SavedPreferences::default();
        eframe::set_value(&mut storage, ORDER_PREFERENCE_KEY, &original);
        assert_eq!(restore_order(Some(&storage)), expected);
        save_order(&expected, &mut storage);
        assert_eq!(restore_order(Some(&storage)), expected);
    }

    #[test]
    fn inspector_disclosure_defaults_and_saved_overrides_survive_reload() {
        fn render(ctx: &egui::Context, section: InspectorSection, sticky: bool) -> bool {
            let mut visible = false;
            let _ = ctx.run_test_ui(egui::RawInput::default(), |ui| {
                ui.push_id((section.id(), sticky), |ui| {
                    let viewport = ui.clip_rect();
                    inspector_section_sized(
                        ui,
                        section.title(),
                        section.id(),
                        true,
                        None,
                        None,
                        sticky.then_some(viewport),
                        |_| visible = true,
                    );
                });
            });
            visible
        }

        for sticky in [false, true] {
            for legacy in [false, true] {
                let ctx = egui::Context::default();
                let mut storage = SavedPreferences::default();
                if legacy {
                    eframe::set_value(
                        &mut storage,
                        PREFERENCE_KEY,
                        &serde_json::from_str::<InspectorPreferences>("{}").unwrap(),
                    );
                }
                let mut app = BenchUpApp::with_document(Document::default(), None, true);
                app.restore_inspector_preferences(&ctx, Some(&storage));
                for section in InspectorSection::ALL {
                    let expected = matches!(
                        section,
                        InspectorSection::Materials | InspectorSection::EntityInfo | InspectorSection::Joints
                            | InspectorSection::MaterialEstimate | InspectorSection::Outliner
                    );
                    assert_eq!(render(&ctx, section, sticky), expected, "{section:?}");
                    set_section_open(&ctx, section.id(), !expected);
                }
                app.persist_inspector_changes(&ctx, Some(&mut storage), false);
                assert!(storage.flushed);
                assert!(!app.project.modified);
                assert!(app.dirty_since.is_none());

                let reloaded_ctx = egui::Context::default();
                let mut reloaded = BenchUpApp::with_document(Document::default(), None, true);
                reloaded.restore_inspector_preferences(&reloaded_ctx, Some(&storage));
                for section in InspectorSection::ALL {
                    assert_eq!(
                        render(&reloaded_ctx, section, !sticky),
                        !section.default_open(),
                        "{section:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn joint_count_leaves_the_chevron_in_the_rightmost_slot() {
        let ctx = egui::Context::default();
        set_section_open(&ctx, InspectorSection::Joints.id(), false);
        let mut header = Rect::NOTHING;
        let output = ctx.run_test_ui(egui::RawInput::default(), |ui| {
            ui.set_width(300.);
            header = inspector_section_sized(
                ui,
                InspectorSection::Joints.title(),
                InspectorSection::Joints.id(),
                false,
                Some(12),
                None,
                None,
                |_| {},
            )
            .inner
            .rect;
        });
        let expected = egui::pos2(
            header.right() - HEADER_CHEVRON_WIDTH / 2. + 2.,
            header.center().y,
        );
        assert!(output.shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Path(path)
                if path.points.len() == 3 && path.points[1].distance(expected) < 0.1)
        }));
    }

    #[test]
    fn default_right_sidebar_order_and_legacy_order_restoration() {
        let visible_right: Vec<_> = restore_order(None)
            .into_iter()
            .filter(|section| section.default_side() == InspectorSide::Right
                && section.visible(SectionVisibility::default()))
            .collect();
        assert_eq!(visible_right, [
            InspectorSection::Materials,
            InspectorSection::EntityInfo,
            InspectorSection::Joints,
            InspectorSection::MaterialEstimate,
        ]);

        let previous = vec![
            InspectorSection::View,
            InspectorSection::Tags,
            InspectorSection::Units,
            InspectorSection::Display,
            InspectorSection::Outliner,
            InspectorSection::EntityInfo,
            InspectorSection::Appearance,
            InspectorSection::Components,
        ];
        let mut storage = SavedPreferences::default();
        eframe::set_value(&mut storage, ORDER_PREFERENCE_KEY, &previous);
        let restored = restore_order(Some(&storage));
        assert_eq!(restored, [
            InspectorSection::Outliner,
            InspectorSection::EntityInfo,
            InspectorSection::Materials,
            InspectorSection::TimeCostEstimates,
            InspectorSection::History,
            InspectorSection::Router,
            InspectorSection::Joints,
            InspectorSection::MaterialEstimate,
        ]);
    }

    #[test]
    fn grit_header_clicks_toggle_and_persist_while_remove_stays_independent() {
        const KEY: &str = "entity/treatment/sanding/grit/80";
        fn frame(ctx: &egui::Context, events: Vec<egui::Event>) -> (Rect, bool) {
            let mut header = Rect::NOTHING;
            let mut removed = false;
            let _ = ctx.run_test_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.set_width(400.);
                    let origin = ui.next_widget_position();
                    let height =
                        (ui.text_style_height(&egui::TextStyle::Button) + 16.).max(36.);
                    header = Rect::from_min_size(origin, egui::vec2(400., height));
                    removed = inspector_section_with_remove(ui, "80 grit", KEY, |ui| {
                        ui.text_label("Sanding controls");
                    });
                },
            );
            (header, removed)
        }
        fn click(ctx: &egui::Context, pos: Pos2) -> bool {
            frame(
                ctx,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            frame(
                ctx,
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            )
            .1
        }
        let ctx = egui::Context::default();
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
        let (header, _) = frame(&ctx, vec![]);
        let open = |ctx: &egui::Context| {
            ctx.data_mut(|data| {
                data.get_temp::<SectionMemory>(section_memory_id())
                    .unwrap()
                    .0[KEY]
            })
        };
        assert!(open(&ctx));
        // Arrow, title, and blank header space each toggle exactly once.
        for x in [10., 60., 240., header.width() - HEADER_CHEVRON_WIDTH / 2.] {
            let pos = egui::pos2(header.left() + x, header.center().y);
            assert!(!click(&ctx, pos));
            assert!(!open(&ctx));
            assert!(!click(&ctx, pos));
            assert!(open(&ctx));
        }
        assert!(click(
            &ctx,
            inspector_header_action_rect(header, HEADER_ACTION_SIZE).center(),
        ));
        assert!(open(&ctx));
        click(&ctx, header.center());
        assert!(!open(&ctx));

        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        let restored_ctx = egui::Context::default();
        app.restore_inspector_preferences(&restored_ctx, Some(&storage));
        frame(&restored_ctx, vec![]);
        assert!(!open(&restored_ctx));
    }

    #[test]
    fn grit_disclosures_keep_identity_and_save_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let alias = "entity/treatment/sanding/grit/80";
        let renamed = "entity/treatment/sanding/grit/1000";
        let key = item_section_key(&ctx, alias);
        assert_ne!(
            key,
            item_section_key(&ctx, "entity/treatment/sanding/grit/120")
        );
        assert_ne!(
            key,
            item_section_key(&ctx, "settings/treatment/sanding/grit/80")
        );
        let id = egui::Id::unique("grit_docked");
        restore_section(&ctx, id, &key, true);
        assert!(
            egui::collapsing_header::CollapsingState::load(&ctx, id)
                .unwrap()
                .is_open()
        );
        set_section_open(&ctx, &key, false);
        rename_item_section(&ctx, alias, renamed);
        assert_eq!(item_section_key(&ctx, renamed), key);

        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        let restored_ctx = egui::Context::default();
        app.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert_eq!(item_section_key(&restored_ctx, renamed), key);
        let moved_id = egui::Id::unique("grit_floating");
        restore_section(&restored_ctx, moved_id, &key, true);
        assert!(
            !egui::collapsing_header::CollapsingState::load(&restored_ctx, moved_id)
                .unwrap()
                .is_open()
        );
        let older: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(older.section_aliases.is_empty());
    }

    #[test]
    fn unit_choices_and_menu_state_save_immediately_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let model = app.doc.model.clone();
        let units = benchup_core::UnitSettings {
            length: LengthUnit::Inches,
            area: AreaUnit::SquareFeet,
            volume: VolumeUnit::Liters,
            angle: AngleUnit::Radians,
            length_format: benchup_core::LengthFormat::Fractional,
            fraction_denominator: 32,
            ..Default::default()
        };
        app.doc.display.units = units;
        app.units_menu_open = true;
        remember_scroll(&ctx, "viewport/units", egui::vec2(0., 40.));
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert_eq!(app.doc.model, model);

        let restored_ctx = egui::Context::default();
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert_eq!(restored.doc.display.units, units);
        assert!(restored.units_menu_open);
        assert_eq!(
            restored.current_inspector_preferences(&restored_ctx).scroll_positions["viewport/units"],
            [0., 40.]
        );
        restored.units_menu_open = false;
        storage.flushed = false;
        restored.persist_inspector_changes(&restored_ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        let reloaded_ctx = egui::Context::default();
        restored.restore_inspector_preferences(&reloaded_ctx, Some(&storage));
        assert!(!restored.units_menu_open);
        assert_eq!(restored.doc.display.units, units);

        let older: InspectorPreferences =
            serde_json::from_str(r#"{"display":{"axes":false}}"#).unwrap();
        assert!(!older.units_menu_open);
        assert_eq!(
            older.display.unwrap().units,
            benchup_core::UnitSettings::default()
        );
    }

    #[test]
    fn grid_choices_and_menu_state_save_immediately_without_a_model_edit() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.grid_menu_open = true;
        app.snap_to_grid = true;
        app.doc.display.grid = false;
        app.doc.display.grid_infinite = false;
        app.doc.display.grid_auto_size = false;
        app.doc.display.grid_fade_beyond_model = false;
        app.doc.display.grid_spacing = 0.25;
        app.doc.display.grid_max_length = 8.;
        let display = app.doc.display.clone();
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert!(app.dirty_since.is_none());

        let restored_ctx = egui::Context::default();
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert_eq!(restored.doc.display, display);
        assert!(restored.snap_to_grid);
        assert!(restored.grid_menu_open);

        restored.grid_menu_open = false;
        storage.flushed = false;
        restored.persist_inspector_changes(&restored_ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert!(!restored.grid_menu_open);

        let older: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(!older.grid_menu_open);
    }

    #[test]
    fn precision_preferences_save_without_a_model_edit_and_restore_each_control() {
        use benchup_core::UnitPrecision;

        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let model = app.doc.model.clone();
        let mut storage = SavedPreferences::default();
        for precision in [
            UnitPrecision {
                length: Some(6),
                ..Default::default()
            },
            UnitPrecision {
                area: Some(1),
                ..Default::default()
            },
            UnitPrecision {
                volume: Some(0),
                ..Default::default()
            },
            UnitPrecision {
                angle: Some(5),
                ..Default::default()
            },
        ] {
            app.doc.display.units.precision = precision;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert_eq!(app.doc.model, model);

            let restored_ctx = egui::Context::default();
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
            assert_eq!(restored.doc.display.units.precision, precision);
            assert!(!restored.project.modified);
        }
    }

    #[test]
    fn older_section_orders_keep_their_layout_and_append_new_sections() {
        let mut storage = SavedPreferences::default();
        eframe::set_value(
            &mut storage,
            ORDER_PREFERENCE_KEY,
            &vec![InspectorSection::Tags, InspectorSection::Display],
        );
        assert_eq!(
            restore_order(Some(&storage)),
            [
                InspectorSection::Materials,
                InspectorSection::EntityInfo,
                InspectorSection::Outliner,
                InspectorSection::TimeCostEstimates,
                InspectorSection::History,
                InspectorSection::Router,
                InspectorSection::Joints,
                InspectorSection::MaterialEstimate,
            ]
        );
    }

    #[test]
    fn materials_append_to_existing_orders_and_save_without_model_edits() {
        let previous = vec![
            InspectorSection::View,
            InspectorSection::Tags,
            InspectorSection::Units,
            InspectorSection::Display,
            InspectorSection::Outliner,
            InspectorSection::EntityInfo,
            InspectorSection::TimeCostEstimates,
            InspectorSection::Components,
        ];
        let mut storage = SavedPreferences::default();
        eframe::set_value(&mut storage, ORDER_PREFERENCE_KEY, &previous);
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.restore_inspector_preferences(&ctx, Some(&storage));
        let mut expected = previous;
        expected.retain(|s| *s != InspectorSection::Outliner && !InspectorSection::LEGACY.contains(s));
        expected.extend([
            InspectorSection::Materials,
            InspectorSection::History,
            InspectorSection::Router,
            InspectorSection::Joints,
            InspectorSection::MaterialEstimate,
            InspectorSection::Outliner,
        ]);
        assert_eq!(app.inspector_order.as_slice(), expected.as_slice());

        // Older preferences have no disclosure entry, so Materials starts expanded.
        let id = egui::Id::unique("materials_default");
        restore_section(
            &ctx,
            id,
            "materials",
            InspectorSection::Materials.default_open(),
        );
        assert!(
            egui::collapsing_header::CollapsingState::load(&ctx, id)
                .unwrap()
                .is_open()
        );
        let model = app.doc.model.clone();
        for open in [false, true] {
            set_section_open(&ctx, "materials", open);
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed);
            assert!(!app.project.modified);
            assert_eq!(app.doc.model, model);

            let reloaded_ctx = egui::Context::default();
            let mut reloaded = BenchUpApp::with_document(Document::default(), None, true);
            reloaded.restore_inspector_preferences(&reloaded_ctx, Some(&storage));
            assert_eq!(reloaded.inspector_order, app.inspector_order);
            let _ = reloaded_ctx.run_test_ui(egui::RawInput::default(), |ui| {
                ui.push_id("floating_materials", |ui| {
                    assert_eq!(restored_header_open(ui, "materials", true), Some(open));
                });
            });
            assert_eq!(reloaded.doc.model, model);
            assert!(!reloaded.project.modified);
        }
    }

    #[test]
    fn material_tools_restore_without_editing_the_model() {
        use material_tools::{GrainChoice, MaterialTool};

        let older: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(older.material_tool, None);
        assert_eq!(older.material_grain, GrainChoice::Custom);

        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.set_tool(Tool::Move);
        app.doc.display.face_style = FaceStyle::Materials;
        app.sync_material_tools();
        app.activate_material_tool(MaterialTool::Stock);
        app.material_grain = GrainChoice::Across;
        app.material_tool_filter = "oak".into();
        app.material_stock_filter = "27".into();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);

        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert_eq!(restored.active_material_tool(), None);
        assert_eq!(restored.material_grain, GrainChoice::Across);
        assert_eq!(restored.material_tool_filter, "oak");
        assert_eq!(restored.material_stock_filter, "27");
        assert_eq!(restored.doc.model, app.doc.model);
        restored.doc.display.face_style = FaceStyle::Shaded;
        restored.sync_material_tools();
        assert_eq!(restored.tool, Tool::Select);
    }

    #[test]
    fn materials_controls_restore_without_changing_the_project() {
        let old: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(old.material_brush, None);

        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut doc = Document::default();
        let brush = materials_sidebar::Brush {
            project: benchup_core::MaterialId::new_v4(),
            material: benchup_core::MaterialId::new_v4(),
        };
        doc.project_id = Some(brush.project);
        doc.model.stock_materials.insert(brush.material, benchup_core::StockMaterial {
            name: "Oak".into(),
            dimensions: [270, 3000, 24000],
            species: None,
        });
        let mut app = BenchUpApp::with_document(doc.clone(), None, true);
        app.project.modified = false;
        app.doc.display.face_style = FaceStyle::Materials;
        app.material_brush = Some(brush);
        app.paint_target = PaintTarget::Material;
        app.set_tool(Tool::Paint);
        remember_scroll(&ctx, "materials/add_catalog", egui::vec2(0., 120.));
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        assert_eq!(app.doc.model, doc.model);

        let ctx = egui::Context::default();
        let mut restored = BenchUpApp::with_document(doc.clone(), None, true);
        restored.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(restored.tool, Tool::Paint);
        assert_eq!(restored.paint_target, PaintTarget::Material);
        assert_eq!(restored.active_material_brush(), Some(brush.material));
        assert_eq!(restored.current_inspector_preferences(&ctx)
            .scroll_positions["materials/add_catalog"], [0., 120.]);
        doc.project_id = Some(benchup_core::MaterialId::new_v4());
        let mut unrelated = BenchUpApp::with_document(doc, None, true);
        unrelated.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(unrelated.active_material_brush(), None);
    }

    #[test]
    fn new_sections_restore_after_click_save_reload_and_layout_change() {
        fn render(ctx: &egui::Context, events: Vec<egui::Event>, moved: bool) -> (Rect, bool) {
            let mut rect = Rect::NOTHING;
            let mut body_visible = false;
            let _ = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(600., 900.))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.push_id(if moved { "floating" } else { "docked" }, |ui| {
                        rect =
                            inspector_section(ui, "Future option", "future_option", false, |ui| {
                                body_visible = true;
                                ui.text_label("Future controls");
                            })
                            .inner
                            .rect;
                    });
                },
            );
            (rect, body_visible)
        }
        let ctx = egui::Context::default();
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.);
        assert!(!render(&ctx, vec![], false).1);
        let (rect, _) = render(&ctx, vec![], false);
        for pressed in [true, false] {
            render(
                &ctx,
                vec![
                    egui::Event::PointerMoved(rect.center()),
                    egui::Event::PointerButton {
                        pos: rect.center(),
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                false,
            );
        }
        assert!(render(&ctx, vec![], false).1);
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        let new_ctx = egui::Context::default();
        new_ctx.style_mut_of(new_ctx.theme(), |style| style.animation_time = 0.);
        let mut refreshed = BenchUpApp::with_document(Document::default(), None, true);
        refreshed.restore_inspector_preferences(&new_ctx, Some(&storage));
        assert!(render(&new_ctx, vec![], true).1);
    }

    #[test]
    fn preferences_with_retired_view_layout_keep_the_camera_and_inspector_width() {
        let mut storage = SavedPreferences::default();
        storage.set_string(PREFERENCE_KEY, r#"(
            width: 372.0,
            camera: Some((yaw: 0.5, pitch: 0.25)),
            viewports: (
                layout: Split(id: 2, horizontal: true, ratio: 0.5,
                    first: Pane(id: 0, tabs: [0], selected: 0),
                    second: Pane(id: 1, tabs: [1], selected: 1)),
                active: 1,
                names: {1: "Plan"},
            ),
        )"#.into());
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let ctx = egui::Context::default();
        app.restore_inspector_preferences(&ctx, Some(&storage));
        assert_eq!(app.inspector_width, 372.);
        assert_eq!((app.doc.camera.yaw, app.doc.camera.pitch), (0.5, 0.25));
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(!storage.get_string(PREFERENCE_KEY).unwrap().contains("viewports:"));
    }

    #[test]
    fn parts_component_library_restores_without_a_model_edit() {
        let defaults: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(!defaults.component_library_open);
        assert!(defaults.component_filter.is_empty());
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.component_library_open = true;
        app.component_filter = "Leg".into();
        remember_scroll(&ctx, "parts/component_library", egui::vec2(0., 48.));
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
        assert!(restored.component_library_open);
        assert_eq!(restored.component_filter, "Leg");
        assert_eq!(
            restored.inspector_preferences.scroll_positions["parts/component_library"],
            [0., 48.],
        );
    }

    #[test]
    fn relationship_visibility_defaults_on_and_survives_reloads_without_model_edits() {
        let legacy: DisplaySettings = serde_json::from_str("{}").unwrap();
        assert!(legacy.show_relationships);
        let ctx = egui::Context::default();
        let mut storage = SavedPreferences::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        assert!(app.doc.display.show_relationships);
        for shown in [false, true] {
            app.doc.display.show_relationships = shown;
            storage.flushed = false;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed && !app.project.modified);
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.doc.display.show_relationships, shown);
            let mut other = Document::default();
            other.display.show_relationships = !shown;
            restored.replace_project(other, None, &ctx);
            assert_eq!(restored.doc.display.show_relationships, shown);
        }
    }

    #[test]
    fn constraint_source_and_reference_modes_save_independently_without_a_model_edit() {
        use parametric::PickMode;
        let legacy: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy.constraint_source_mode, PickMode::Object);
        assert_eq!(legacy.constraint_reference_mode, PickMode::Object);
        assert_eq!(legacy.constraint_geometry_reference_mode, None);
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        for (source, reference, geometry) in [
            (PickMode::Edge, PickMode::Object, None),
            (PickMode::Edge, PickMode::Edge, None),
            (PickMode::Edge, PickMode::Edge, Some(PickMode::Point)),
            (PickMode::Face, PickMode::Edge, Some(PickMode::Point)),
            (PickMode::Point, PickMode::Object, Some(PickMode::Face)),
            (PickMode::Object, PickMode::Edge, Some(PickMode::Object)),
        ] {
            storage.flushed = false;
            app.constraint_source_mode = source;
            app.constraint_reference_mode = reference;
            app.constraint_geometry_reference_mode = geometry;
            app.persist_inspector_changes(&ctx, Some(&mut storage), false);
            assert!(storage.flushed && !app.project.modified);
            let mut restored = BenchUpApp::with_document(Document::default(), None, true);
            restored.restore_inspector_preferences(&egui::Context::default(), Some(&storage));
            assert_eq!(restored.constraint_source_mode, source);
            assert_eq!(restored.constraint_reference_mode, reference);
            assert_eq!(restored.constraint_geometry_reference_mode, geometry);
        }
    }

    #[test]
    fn parametric_menu_and_section_restore_without_model_edits() {
        let legacy: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(!legacy.variables_menu_open);
        assert_eq!(legacy.constraint_sheet_position, None);
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.variables_menu_open = true;
        app.constraint_variables_tab = true;
        app.constraint_sheet_position = Some([0.25, 0.5]);
        set_section_open(&ctx, "parametric_edges", true);
        remember_scroll(&ctx, "toolbar_variables/results", egui::vec2(0., 40.));
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed && !app.project.modified);
        let ctx = egui::Context::default();
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&ctx, Some(&storage));
        assert!(restored.variables_menu_open);
        assert!(restored.constraint_variables_tab);
        assert_eq!(restored.constraint_sheet_position, Some([0.25, 0.5]));
        assert_eq!(remembered_section_open(&ctx, "parametric_edges"), Some(true));
        assert_eq!(restored.current_inspector_preferences(&ctx).scroll_positions["toolbar_variables/results"], [0., 40.]);
    }

    #[test]
    fn tags_menu_saves_open_state_and_scroll_without_model_edits() {
        let legacy: InspectorPreferences = serde_json::from_str("{}").unwrap();
        assert!(!legacy.tags_menu_open);

        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let tag = app.doc.model.add_tag("Original project").unwrap();
        app.doc.model.tags.get_mut(&tag).unwrap().visible = false;
        app.tags_menu_open = true;
        remember_scroll(&ctx, "toolbar_tags/results", egui::vec2(0., 45.));
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);

        let restored_ctx = egui::Context::default();
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert!(restored.tags_menu_open);
        assert!(restored.doc.model.tags.is_empty());
        assert_eq!(
            restored.current_inspector_preferences(&restored_ctx).scroll_positions["toolbar_tags/results"],
            [0., 45.],
        );
    }

    #[test]
    fn display_menu_restores_camera_preferences_without_copying_another_models_framing() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let legacy = serde_json::from_str::<InspectorPreferences>("{}").unwrap();
        assert!(!legacy.display_menu_open);
        assert_eq!(legacy.display_menu_tab, DisplayMenuTab::Style);
        app.display_menu_open = true;
        app.display_menu_tab = DisplayMenuTab::Camera;
        app.doc.camera.projection = Projection::Parallel;
        app.doc.camera.fov = 70_f64.to_radians();
        app.doc
            .camera
            .set_standard_view(benchup_core::StandardView::Top);
        app.doc.camera.target = DVec3::splat(500.);
        app.doc.camera.distance = 300.;
        set_section_open(&ctx, "display_environment", false);
        set_section_open(&ctx, "edge_style", true);
        remember_scroll(&ctx, "viewport/display/style", egui::vec2(0., 40.));
        remember_scroll(&ctx, "viewport/display/environment", egui::vec2(0., 100.));
        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        assert!(!app.project.modified);
        let mut doc = Document::default();
        doc.camera.target = DVec3::new(1., 2., 3.);
        doc.camera.distance = 42.;
        let refreshed_ctx = egui::Context::default();
        let mut refreshed = BenchUpApp::with_document(doc.clone(), None, true);
        refreshed.restore_inspector_preferences(&refreshed_ctx, Some(&storage));
        assert!(refreshed.display_menu_open);
        assert_eq!(refreshed.display_menu_tab, DisplayMenuTab::Camera);
        assert_eq!(refreshed.doc.camera.target, doc.camera.target);
        assert_eq!(refreshed.doc.camera.distance, doc.camera.distance);
        assert_eq!(
            CameraPreferences::capture(&refreshed.doc.camera),
            CameraPreferences::capture(&app.doc.camera)
        );
        let _ = refreshed_ctx.run_test_ui(egui::RawInput::default(), |ui| {
            ui.push_id("viewport/display", |ui| {
                assert_eq!(restored_header_open(ui, "display_environment", true), Some(false));
                assert_eq!(restored_header_open(ui, "edge_style", false), Some(true));
            });
        });
        let mut preferences = refreshed.current_inspector_preferences(&refreshed_ctx);
        assert_eq!(preferences.scroll_positions["viewport/display/style"], [0., 40.]);
        assert_eq!(preferences.scroll_positions["viewport/display/environment"], [0., 100.]);
        preferences.camera.as_mut().unwrap().fov = f64::NAN;
        // Exercise validation directly: JSON/RON need not preserve non-finite values.
        let before = refreshed.doc.camera.clone();
        preferences
            .camera
            .unwrap()
            .restore(&mut refreshed.doc.camera);
        assert_eq!(refreshed.doc.camera, before);
    }

    #[test]
    fn new_project_restores_the_design_workspace_in_shape_mode() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        let sections = [InspectorSection::EntityInfo, InspectorSection::Joints];
        app.main_section = MainSection::CutList;
        app.doc.display.face_style = FaceStyle::Materials;
        app.inspector = false;
        for section in sections {
            set_section_open(&ctx, section.id(), false);
        }

        app.request_project(projects::Action::New, &ctx);

        assert_eq!(app.main_section, MainSection::Design);
        assert_eq!(app.doc.display.face_style, FaceStyle::Materials);
        assert!(app.inspector);
        let preferences = app.current_inspector_preferences(&ctx);
        for section in sections {
            assert_eq!(preferences.sections.get(section.id()), Some(&true));
        }
        assert!(!app.project.modified);

        let mut storage = SavedPreferences::default();
        app.persist_inspector_changes(&ctx, Some(&mut storage), false);
        assert!(storage.flushed);
        let restored_ctx = egui::Context::default();
        let mut restored = BenchUpApp::with_document(Document::default(), None, true);
        restored.restore_inspector_preferences(&restored_ctx, Some(&storage));
        assert_eq!(restored.main_section, MainSection::Design);
        assert_eq!(restored.doc.display.face_style, FaceStyle::Materials);
        assert!(restored.inspector);
        let preferences = restored.current_inspector_preferences(&restored_ctx);
        for section in sections {
            assert_eq!(preferences.sections.get(section.id()), Some(&true));
        }
    }

    #[test]
    fn new_projects_keep_preferences_and_opened_projects_use_their_own_display() {
        let ctx = egui::Context::default();
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.doc.display.axes = false;
        app.doc.display.fog = true;
        app.component_filter = "Cabinet".into();
        app.doc.camera.projection = Projection::Parallel;
        app.doc.camera.fov = 60_f64.to_radians();
        app.doc
            .camera
            .set_standard_view(benchup_core::StandardView::Top);
        app.doc.camera.target = DVec3::splat(100.);
        app.doc.camera.distance = 200.;
        let expected_camera = Camera {
            projection: Projection::Perspective,
            fov: app.doc.camera.fov,
            distance: 1.5 / 30_f64.to_radians().tan(),
            ..Camera::default()
        };
        app.new_model(&ctx);
        assert!(!app.doc.display.axes);
        assert!(app.doc.display.fog);
        assert_eq!(app.component_filter, "Cabinet");
        assert_eq!(app.doc.camera, expected_camera);
        assert!(!app.project.modified);
        let mut saved = Document::default();
        saved.camera.projection = Projection::Parallel;
        let saved_camera = saved.camera.clone();
        app.replace_project(saved, Some("opened.bup".into()), &ctx);
        assert_eq!(app.doc.display, DisplaySettings::default());
        assert_eq!(app.doc.camera, saved_camera);
        assert_eq!(app.component_filter, "Cabinet");
    }
}

impl InspectorSection {
    pub(super) const COUNT: usize = 8;
    const LEGACY: [Self; 8] = [
        Self::Components,
        Self::Units,
        Self::Tags,
        Self::Display,
        Self::View,
        Self::Fasteners,
        Self::ParametricEdges,
        Self::Appearance,
    ];

    pub(super) const ALL: [Self; Self::COUNT] = [
        Self::Materials,
        Self::EntityInfo,
        Self::Outliner,
        Self::TimeCostEstimates,
        Self::History,
        Self::Router,
        Self::Joints,
        Self::MaterialEstimate,
    ];

    fn default_open(self) -> bool {
        matches!(self, Self::Materials | Self::EntityInfo | Self::Joints | Self::MaterialEstimate | Self::Outliner)
    }

    fn visible(self, visibility: SectionVisibility) -> bool {
        match self {
            Self::History
            | Self::Components
            | Self::TimeCostEstimates
            | Self::Units
            | Self::Tags
            | Self::Display
            | Self::View
            | Self::Fasteners
            | Self::ParametricEdges
            | Self::Appearance => false,
            Self::Joints | Self::Materials | Self::MaterialEstimate => true,
            Self::Router => visibility.show_router,
            _ => true,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Outliner => tr!("cutting_view.parts"),
            Self::EntityInfo => tr!("sidebar.properties"),
            Self::Components => tr!("sidebar.components"),
            Self::Tags => tr!("sidebar.tags"),
            Self::Display => tr!("sidebar.display"),
            Self::View => tr!("sidebar.view"),
            Self::Units => tr!("sidebar.units"),
            Self::TimeCostEstimates => tr!("sidebar.time_cost_estimates"),
            Self::Materials => tr!("design.project_materials"),
            Self::MaterialEstimate => tr!("design.material_estimate"),
            Self::ParametricEdges => tr!("pv.constraints"),
            Self::Appearance => tr!("app.appearance"),
            Self::Router => tr!("router.router"),
            Self::Joints => tr!("sidebar.joints"),
            Self::History => tr!("sidebar.history"),
            Self::Fasteners => tr!("sidebar.automatic_fasteners"),
        }
    }

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Outliner => "outliner",
            Self::EntityInfo => "entity_info",
            Self::Components => "components",
            Self::Tags => "tags",
            Self::Display => "display",
            Self::View => "view",
            Self::Units => "units",
            Self::TimeCostEstimates => "time_cost_estimates",
            Self::Materials => "materials",
            Self::MaterialEstimate => "material_estimate",
            Self::ParametricEdges => "parametric_edges",
            Self::History => "history",
            Self::Appearance => "entity_appearance",
            Self::Router => "router",
            Self::Joints => "joints",
            Self::Fasteners => "connections/fasteners",
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

pub(super) const INSPECTOR_MARGIN: i8 = 10;
const FLUSH_BODY_MARGIN: egui::Margin = egui::Margin::symmetric(4, 2);

const HEADER_CHEVRON_WIDTH: f32 = 36.;
const HEADER_ACTION_SIZE: f32 = 32.;

pub(super) fn header_add_button(
    ui: &egui::Ui,
    rect: Rect,
    id_salt: &'static str,
    label: &'static str,
    active: bool,
) -> egui::Response {
    let button = ui.interact(rect, ui.make_persistent_id(id_salt), Sense::click_and_drag())
        .accessible_name(label)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label);
    button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, button.enabled(), label));
    let colors = Palette::for_ui(ui);
    let highlighted = button.hovered()
        || button.has_focus()
        || active
        || egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&button));
    if highlighted {
        ui.painter().rect_filled(rect, 8, colors.hovered);
    }
    let stroke = Stroke::new(1.3, if highlighted { colors.ink } else { colors.muted });
    let center = rect.center();
    // The prototype uses a 16-point icon with a 14/24-em cross.
    for axis in [egui::vec2(4.67, 0.), egui::vec2(0., 4.67)] {
        ui.painter().line_segment([center - axis, center + axis], stroke);
    }
    button
}

pub(super) fn parts_header_width(ui: &egui::Ui) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let text = PartsGrouping::ALL
        .into_iter()
        .map(|mode| {
            ui.painter()
                .layout_no_wrap(mode.label().into(), font.clone(), Color32::WHITE)
                .size()
                .x
        })
        .fold(0., f32::max);
    text.ceil()
        + ui.spacing().icon_width
        + ui.spacing().icon_spacing
        + 2. * ui.spacing().button_padding.x
        + 36.
}

const MATERIAL_ADD_WIDTH: f32 = 64.;
const INSPECTOR_BODY: &str = "inspector_section_body";

fn inspector_body<R>(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope_builder(
        egui::UiBuilder::new().ui_stack_info(egui::UiStackInfo::default().with_tag(INSPECTOR_BODY)),
        contents,
    )
    .inner
}

fn nested_inspector_header(ui: &egui::Ui) -> bool {
    ui.stack()
        .iter()
        .any(|stack| stack.tags().contains(INSPECTOR_BODY))
}

fn inspector_header_height(ui: &egui::Ui, nested: bool) -> f32 {
    let (padding, minimum) = if nested {
        (6., 26.)
    } else {
        (12., HEADER_ACTION_SIZE)
    };
    (ui.text_style_height(&egui::TextStyle::Button) + padding).max(minimum)
}

fn inspector_header_rect(ui: &mut egui::Ui, flush: bool) -> Rect {
    let nested = nested_inspector_header(ui);
    let indent = if nested && !flush { 10. } else { 0. };
    let height = inspector_header_height(ui, nested);
    let mut rect = ui
        .allocate_space(egui::vec2(ui.available_width(), height))
        .1;
    rect.min.x = (rect.min.x + indent).min(rect.max.x);
    rect
}

fn inspector_header_action_rect(header: Rect, width: f32) -> Rect {
    Rect::from_center_size(
        egui::pos2(
            header.right() - HEADER_CHEVRON_WIDTH - width / 2.,
            header.center().y,
        ),
        egui::vec2(width, HEADER_ACTION_SIZE),
    )
}

#[derive(Clone, Copy)]
pub(super) enum InspectorHeaderAction {
    None,
    BeforeChevron,
    AddBeforeChevron,
    AtRight,
    AddAtRight,
}

impl InspectorHeaderAction {
    fn trailing_width(self, ui: &egui::Ui) -> f32 {
        match self {
            Self::AtRight => parts_header_width(ui),
            Self::AddAtRight => HEADER_ACTION_SIZE,
            _ => 0.,
        }
    }
}

fn inspector_header(
    ui: &egui::Ui,
    rect: Rect,
    title: &str,
    id: egui::Id,
    state: Option<&mut egui::collapsing_header::CollapsingState>,
    style: SectionStyle<'_>,
    sticky: bool,
) -> egui::Response {
    let SectionStyle {
        action,
        count,
        note,
        compact,
        divider,
        ..
    } = style;
    let colors = Palette::for_ui(ui);
    let sense = if sticky {
        Sense::click_and_drag()
    } else if state.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let trailing_edge = (rect.right() - action.trailing_width(ui)).max(rect.left());
    let mut hit_rect = rect;
    hit_rect.max.x = trailing_edge;
    let mut header = ui.interact(hit_rect, id, sense);
    let openness = if let Some(state) = state {
        if header.clicked() {
            state.toggle(ui);
            header.mark_changed();
        }
        header.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::DisclosureTriangle, ui.is_enabled(), title)
        });
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_expanded(state.is_open());
        });
        Some(state.openness(ui.ctx()))
    } else {
        header
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Heading, ui.is_enabled(), title));
        None
    };

    let painter = ui.painter();
    if sticky {
        // Cover any content that has scrolled underneath the pinned header.
        painter.rect_filled(rect, 0, Palette::sidebar_fill(ui));
    }
    let visuals = ui.style().interact(&header);
    let nested = nested_inspector_header(ui);
    let fill = if !header.hovered() && (compact || ui.visuals().dark_mode) {
        Color32::TRANSPARENT
    } else if !header.hovered() && nested {
        colors.hovered
    } else {
        visuals.weak_bg_fill
    };
    painter.rect_filled(rect, 6, fill);

    let title_left = rect.left()
        + if nested && style.flush {
            2.
        } else if nested {
            8.
        } else if compact {
            6.
        } else {
            2.
        };
    let title_right = match action {
        InspectorHeaderAction::BeforeChevron => inspector_header_action_rect(rect, HEADER_ACTION_SIZE).left(),
        InspectorHeaderAction::AddBeforeChevron => inspector_header_action_rect(rect, MATERIAL_ADD_WIDTH).left(),
        _ if openness.is_some() => trailing_edge - HEADER_CHEVRON_WIDTH,
        InspectorHeaderAction::AddAtRight => (trailing_edge - 8.).max(title_left),
        _ => trailing_edge,
    };
    let title = match style.heading_size {
        Some(size) => crate::theme::semibold_text(title, size),
        None => section_label(ui, title),
    };
    let secondary = crate::theme::PartsTextColors::for_ui(ui);
    if divider {
        painter.hline(rect.x_range(), rect.top(), Stroke::new(1., colors.border));
    }
    let detail_color = if compact || note.is_some() {
        secondary.muted
    } else {
        secondary.faint
    };
    let detail = note
        .map(str::to_owned)
        .or_else(|| count.map(|count| count.to_string()));
    let detail_galley = detail.map(|detail| {
        painter.layout_no_wrap(detail, FontId::proportional(text_size::SMALL), detail_color)
    });
    let galley = egui::WidgetText::from(title).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        (title_right
            - title_left
            - detail_galley
                .as_ref()
                .map_or(0., |count| count.size().x + 6.))
        .max(0.),
        egui::TextStyle::Button,
    );
    if let Some(detail) = detail_galley {
        let detail_left = if (compact && style.heading_size.is_none()) || note.is_some() {
            title_right - detail.size().x
        } else {
            title_left + galley.size().x + 6.
        };
        let position = egui::pos2(detail_left, rect.center().y - detail.size().y * 0.5);
        painter
            .with_clip_rect(
                Rect::from_min_max(rect.min, egui::pos2(title_right, rect.bottom()))
                    .intersect(ui.clip_rect()),
            )
            .galley(position, detail, detail_color);
    }
    painter.galley(
        egui::pos2(title_left, rect.center().y - galley.size().y * 0.5),
        galley,
        colors.ink,
    );

    if let Some(openness) = openness {
        let center = egui::pos2(trailing_edge - HEADER_CHEVRON_WIDTH / 2., rect.center().y);
        let rotation = egui::emath::Rot2::from_angle(openness * std::f32::consts::FRAC_PI_2);
        let points = [
            egui::vec2(-2., -4.),
            egui::vec2(2., 0.),
            egui::vec2(-2., 4.),
        ]
        .map(|point| center + rotation * point);
        painter.add(egui::Shape::line(
            points.to_vec(),
            Stroke::new(1.5, colors.muted),
        ));
    }
    header
}

#[cfg(test)]
pub(super) fn inspector_section_with_remove(
    ui: &mut egui::Ui,
    title: &str,
    key: &str,
    contents: impl FnOnce(&mut egui::Ui),
) -> bool {
    ui.push_id(key, |ui| {
        let id = ui.make_persistent_id(key);
        restore_section(ui.ctx(), id, key, true);
        let mut state =
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true);
        let rect = inspector_header_rect(ui, false);
        inspector_header(
            ui,
            rect,
            title,
            id,
            Some(&mut state),
            SectionStyle {
                default_open: true,
                action: InspectorHeaderAction::BeforeChevron,
                count: None,
                note: None,
                compact: false,
                heading_size: None,
                divider: false,
                flush: false,
            },
            false,
        );
        let remove_rect = inspector_header_action_rect(rect, HEADER_ACTION_SIZE);
        let colors = Palette::for_ui(ui);
        let remove = ui
            .put(
                remove_rect,
                egui::Button::new(RichText::new(tr!("sidebar.format")).color(colors.muted))
                    .min_size(remove_rect.size())
                    .stroke(Stroke::NONE),
            )
            .on_hover_text(tr!("sidebar.remove_this_grit"))
            .clicked();
        state.show_body_unindented(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin {
                    left: 18,
                    right: 4,
                    top: 4,
                    bottom: 4,
                })
                .show(ui, |ui| inspector_body(ui, contents));
        });
        remember_section(ui.ctx(), id, key);
        remove
    })
    .inner
}

pub(super) fn inspector_section<R>(
    ui: &mut egui::Ui,
    title: &str,
    id: &'static str,
    primary: bool,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<egui::Response> {
    inspector_section_sized(ui, title, id, primary, None, None, None, contents)
}

fn inspector_section_sized<R>(
    ui: &mut egui::Ui,
    title: &str,
    key: &'static str,
    primary: bool,
    count: Option<usize>,
    fill_height: Option<f32>,
    sticky_viewport: Option<Rect>,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<egui::Response> {
    let compact = matches!(key, "entity_info" | "joints" | "materials" | "material_estimate");
    let style = SectionStyle {
        default_open: InspectorSection::ALL
            .into_iter()
            .find(|section| section.id() == key)
            .map_or(primary, InspectorSection::default_open),
        action: match key {
            "materials" => InspectorHeaderAction::AddBeforeChevron,
            "time_cost_estimates" => InspectorHeaderAction::BeforeChevron,
            "outliner" => InspectorHeaderAction::AtRight,
            _ => InspectorHeaderAction::None,
        },
        count,
        note: None,
        compact,
        heading_size: None,
        divider: compact && count.is_some(),
        flush: matches!(key, "outliner" | "checks/errors" | "checks/warnings" | "checks/notes"
            | "checks/deferred" | "checks/resolved"),
    };
    inspector_section_styled(ui, title, key, style, fill_height, sticky_viewport, contents)
}

/// How a sidebar section's header and body are drawn.
#[derive(Clone, Copy)]
struct SectionStyle<'a> {
    default_open: bool,
    action: InspectorHeaderAction,
    count: Option<usize>,
    note: Option<&'a str>,
    heading_size: Option<f32>,
    compact: bool,
    divider: bool,
    /// Uses tighter spacing for lists that draw their own rows.
    flush: bool,
}

fn inspector_section_styled<R>(
    ui: &mut egui::Ui,
    title: &str,
    key: &'static str,
    style: SectionStyle<'_>,
    fill_height: Option<f32>,
    sticky_viewport: Option<Rect>,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<egui::Response> {
    let SectionStyle {
        default_open,
        compact,
        flush,
        ..
    } = style;
    let id = ui.make_persistent_id(key);
    // A lone section fills its pane without changing its saved disclosure.
    let mut state = fill_height.is_none().then(|| {
        restore_section(ui.ctx(), id, key, default_open);
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, default_open)
    });

    ui.scope(|ui| {
        ui.set_min_width(ui.available_width());
        let body_margin = if flush && nested_inspector_header(ui) {
            // List rows draw their own icon and text gutters.
            egui::Margin::symmetric(0, 4)
        } else if nested_inspector_header(ui) {
            egui::Margin {
                left: 18,
                right: 4,
                top: 4,
                bottom: 4,
            }
        } else if flush {
            ui.spacing_mut().item_spacing.y = 4.;
            FLUSH_BODY_MARGIN
        } else if compact {
            egui::Margin::symmetric(6, 4)
        } else {
            egui::Margin::symmetric(4, 0)
        };
        let natural_rect = inspector_header_rect(ui, flush);
        let body = |ui: &mut egui::Ui| {
            egui::Frame::NONE.inner_margin(body_margin).show(ui, |ui| {
                if let Some(height) = fill_height {
                    // The frame adds its bottom margin after measuring the body.
                    let bottom = natural_rect.top() + height - body_margin.bottomf();
                    ui.set_min_height((bottom - ui.cursor().min.y).max(0.));
                }
                inspector_body(ui, contents)
            });
        };

        let show_body =
            |ui: &mut egui::Ui, state: Option<&mut egui::collapsing_header::CollapsingState>| {
                if let Some(state) = state {
                    state.show_body_unindented(ui, body);
                } else {
                    ui.scope(body);
                }
            };
        let header = if let Some(viewport) = sticky_viewport {
            show_body(ui, state.as_mut());
            // The next section pushes the pinned header out as the body scrolls past.
            let height = natural_rect.height();
            let top = natural_rect
                .top()
                .max(viewport.top())
                .min(ui.min_rect().bottom() - height);
            let rect = natural_rect.translate(egui::vec2(0., top - natural_rect.top()));
            let layer = egui::LayerId::new(ui.layer_id().order, id.with("sticky"));
            ui.ctx().set_sublayer(ui.layer_id(), layer);
            let mut header_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("sticky_header")
                    .layer_id(layer)
                    .max_rect(rect),
            );
            header_ui.set_clip_rect(viewport.intersect(ui.clip_rect()));
            let header = inspector_header(
                &header_ui,
                rect,
                title,
                id,
                state.as_mut(),
                style,
                true,
            );
            if let Some(state) = &state {
                state.store(ui.ctx());
            }
            header
        } else {
            let header = inspector_header(
                ui,
                natural_rect,
                title,
                id,
                state.as_mut(),
                style,
                false,
            );
            show_body(ui, state.as_mut());
            header
        };
        if state.is_some() {
            remember_section(ui.ctx(), id, key);
        }
        header
    })
}

/// A compact two-way choice between the whole project and the selection, shared by
/// the stages that cover either. `hover` explains what the whole project and the
/// selection cover, in that order. The selection is disabled when nothing is selected.
pub(super) fn scope_control(
    ui: &mut egui::Ui,
    selection: &mut bool,
    can_select: bool,
    hover: [&str; 2],
) {
    let height = ui.spacing().interact_size.y;
    crate::theme::segment_group_sized(ui, 2, height, ui.spacing().button_padding, |ui| {
        let width = (ui.available_width() - ui.spacing().item_spacing.x).max(0.) / 2.;
        for (value, label, hover, enabled) in [
            (false, tr!("estimate_stage.scope_whole"), hover[0], true),
            (true, tr!("estimate_stage.scope_selection"), hover[1], can_select),
        ] {
            let response = ui
                .add_enabled_ui(enabled, |ui| {
                    ui.add_sized(
                        [width, height],
                        egui::Button::selectable(*selection == value, label).truncate(),
                    )
                })
                .inner
                .on_hover_text(hover)
                .on_disabled_hover_text(hover);
            if response.clicked() {
                *selection = value;
            }
        }
    });
}

impl BenchUpApp {
    pub(super) fn begin_component_placement(&mut self, id: u64, ctx: &egui::Context) {
        if !self
            .doc
            .model
            .objects
            .get(&id)
            .is_some_and(|o| matches!(o.kind, ObjectKind::Component { .. }))
        {
            return;
        }
        let mut model = self.doc.model.copy_entities(&BTreeSet::from([id]));
        // An instance placed from the library starts visible and unlocked.
        model.hidden.remove(&id);
        model.locked.remove(&id);
        model.entity_tags.remove(&id);
        let points = model.vertices.values().map(|v| v.position).chain(
            model
                .dimensions
                .values()
                .flat_map(|dimension| dimension.annotation_points(&model)),
        );
        let mut points = points.chain(model.texts.values().flat_map(|t| t.layout(&model)));
        let Some(first) = points.next() else {
            self.say(ctx, tr!("sidebar.this_component_is_empty"));
            return;
        };
        let anchor = points.fold(first, |lo, point| lo.min(point));
        let clipboard = GeometryClipboard { model, anchor };
        if matches!(self.main_section, MainSection::CutList | MainSection::Estimate) {
            self.switch_section_selection(MainSection::Design, true, ctx);
        }
        self.set_tool(Tool::Move);
        self.paste_preview = Some(PastePreview {
            clipboard,
            point: self.doc.camera.target,
        });
        self.say(ctx, tr!("sidebar.click_to_place_the_component_escape_to_cancel"));
    }

    pub(super) fn view_menu(&mut self, ui: &mut egui::Ui) {
        let mut before = self.doc.display.clone();
        let d = &mut self.doc.display;

        // Display modes and editing emphasis.
        Self::menu_checkbox(ui, &mut d.x_ray, tr!("sidebar.x_ray"));
        Self::menu_checkbox(ui, &mut d.color_by_tag, tr!("sidebar.color_by_tag"));
        if Self::menu_checkbox(ui, &mut d.group_emphasis, tr!("sidebar.emphasize_group"))
            .on_hover_text(tr!("sidebar.emphasize_the_group_component_currently_being_edited_and"))
            .changed()
        {
            ui.ctx().request_repaint();
        }
        Self::menu_checkbox(
            ui,
            &mut d.move_wireframe,
            tr!("sidebar.move_wireframe"),
        );
        ui.separator();

        // Hidden model content.
        for (value, label) in [
            (&mut d.hidden_geometry, tr!("sidebar.hidden_geometry")),
            (&mut d.hidden_objects, tr!("sidebar.hidden_objects")),
        ] {
            Self::menu_checkbox(ui, value, label);
        }
        ui.separator();

        // Model annotations and woodworking details.
        Self::menu_checkbox(ui, &mut d.group_names, tr!("sidebar.group_names"));
        Self::menu_checkbox(ui, &mut d.dimensions, tr!("sidebar.placed_dimensions"));
        if self.main_section == MainSection::Design {
            Self::menu_checkbox(ui, &mut d.selected_dimensions, tr!("sidebar.selected_dimensions"));
        }
        for (value, label) in [
            (&mut d.dimension_input_overlay, tr!("sidebar.floating_dimension_input")),
            (&mut d.grain_direction, tr!("grain_direction.show")),
            (&mut d.wood_joinery, tr!("sidebar.wood_joinery")),
        ] {
            Self::menu_checkbox(ui, value, label);
        }
        ui.separator();

        // Construction aids.
        for (value, label) in [
            (&mut d.axes, tr!("sidebar.axes")),
            (&mut d.grid, tr!("sidebar.grid")),
            (&mut d.guides, tr!("sidebar.guides")),
        ] {
            Self::menu_checkbox(ui, value, label);
        }

        // These application preferences do not modify the project.
        before.selected_dimensions = d.selected_dimensions;
        before.dimension_input_overlay = d.dimension_input_overlay;
        before.grain_direction = d.grain_direction;
        before.group_emphasis = d.group_emphasis;
        if before != self.doc.display {
            self.changed(ui.ctx());
        }
        ui.separator();
        self.sections_menu(ui);
        self.reference_volume_menu(ui);
        ui.separator();
        Self::menu_checkbox(
            ui,
            &mut self.doc.display.tool_tooltips,
            tr!("app.show_tool_tooltips"),
        );
    }
}

impl BenchUpApp {
    pub(super) fn history_contents(&mut self, ui: &mut egui::Ui) {

        let current = self.doc.history.position();
        let labels: Vec<String> = self.doc.history.attributed_labels().map(|(label, author, timestamp)| {
            let who = author.map(|a| format!("{} ({})", a.name, if a.kind == "guest" { tr!("sidebar.guest") } else if a.verified { tr!("sidebar.server_verified_account") } else { tr!("sidebar.unverified") })).unwrap_or_else(|| tr!("sidebar.unknown_author").into());
            let when = timestamp.map(|t| tr!("sidebar.utc", t = t)).unwrap_or_default();
            tr!("sidebar.history_entry_detail", label = label, who = who, when = when)
        }).collect();
        if labels.is_empty() {
            crate::empty_state::EmptyState::new(tr!("sidebar.no_modifications_yet"),
                tr!("sidebar.changes_to_your_project_will_appear_here_make")).show(ui);
            return;
        }
        ui.text_label(tr!("sidebar.hover_to_preview_an_edit_click_to_restore"));
        ui.weak(tr!("sidebar.up_to_100_edits_are_saved_with_this"));
        let latest = labels.len();
        let mut target = None;
        let mut preview = None;
        let scroll = restored_scroll_area(
            ui,
            "history_entries",
            egui::ScrollArea::vertical()
                .id_salt("history_entries")
                .max_height(360.)
                .auto_shrink([false, true]),
        )
        .show(ui, |ui| {
            for (position, label) in std::iter::once((0, tr!("sidebar.oldest_retained_state").to_owned()))
                .chain(
                    labels
                        .into_iter()
                        .enumerate()
                        .map(|(index, label)| (index + 1, label)),
                )
                .rev()
            {
                let suffix = if position == current {
                    tr!("sidebar.current")
                } else if position > current {
                    tr!("sidebar.undone")
                } else {
                    ""
                };
                let response = ui
                    .push_id(position, |ui| {
                        ui.add_sized(
                            [ui.available_width(), 28.],
                            egui::Button::new(tr!("sidebar.history_entry", latest - position, label = label, suffix = suffix))
                                .selected(position == current)
                                .wrap(),
                        )
                    })
                    .inner;
                if response.hovered() {
                    preview = Some(position);
                }
                if response.clicked() && position != current {
                    target = Some(position);
                }
            }
        });
        remember_scroll(ui.ctx(), "history_entries", scroll.state.clamped_offset());
        for action in self.doc.history.actions().iter().rev().take(5) {
            let who = action.author.as_ref().map(|a| format!("{} ({})", a.name, if a.kind == "guest" { tr!("sidebar.guest") } else if a.verified { tr!("sidebar.server_verified_account") } else { tr!("sidebar.unverified") })).unwrap_or_else(|| tr!("sidebar.unknown_author").into());
            ui.weak(tr!("sidebar.utc_2", action.action, who, action.timestamp.map(|t| t.to_string()).unwrap_or_else(|| tr!("sidebar.unknown_time").into())));
        }
        if let Some(target) = target {
            self.navigate_history(ui.ctx(), target);
        } else if let Some(position) = preview {
            self.preview_history(position);
        }
    }
}

#[cfg(test)]
mod face_center_preference_tests {
    use super::*;
    #[derive(Default)]
    struct SavedPreferences(std::collections::BTreeMap<String,String>);
    impl eframe::Storage for SavedPreferences {
        fn get_string(&self,key:&str)->Option<String>{self.0.get(key).cloned()}
        fn set_string(&mut self,key:&str,value:String){self.0.insert(key.into(),value);}
        fn remove_string(&mut self,key:&str){self.0.remove(key);}
        fn flush(&mut self){}
    }

    #[test]
    fn face_center_toggle_persists_without_an_edit_and_defaults_for_older_settings() {
        let ctx=egui::Context::default();
        let mut storage=SavedPreferences::default();
        let mut app=BenchUpApp::with_document(Document::default(),None,true);
        assert!(app.snap_to_face_center);
        app.snap_to_face_center=false;
        app.persist_inspector_changes(&ctx,Some(&mut storage),false);
        let mut restored=BenchUpApp::with_document(Document::default(),None,true);
        restored.restore_inspector_preferences(&egui::Context::default(),Some(&storage));
        assert!(!restored.snap_to_face_center);
        let older:SnappingPreferences=serde_json::from_str(r#"{"geometry":true,"faces":false}"#).unwrap();
        assert!(older.face_centers);
        assert!(!older.measurements);
    }
}

// Keep the saved order of visible slots and append any missing slots.
pub(super) fn normalized_tool_rail_order(saved: &[Tool]) -> Vec<Tool> {
    let mut order = Vec::with_capacity(Tool::RAIL.len());
    for &tool in saved.iter().chain(Tool::RAIL.iter()) {
        if Tool::RAIL.contains(&tool) && !order.contains(&tool) {
            order.push(tool);
        }
    }
    order
}
