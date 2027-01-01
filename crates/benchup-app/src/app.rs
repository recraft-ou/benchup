use crate::color_theme::{Appearance, ColorTheme, ColorThemes, Surfaces, error_text, warning_text};
#[cfg(test)]
use crate::cutting_plan::CutReport;
use crate::natural_text::TextUi as _;
use crate::{
    icons,
    modal::{Modal, primary_button},
    renderer, storage,
    theme::*,
};
#[cfg(test)]
use benchup_core::History;
use benchup_core::document::SectionView;
#[cfg(test)]
use benchup_core::infer_move_with_snapping;
use benchup_core::inference::AxisConstraint;
use benchup_core::modeling::FlipDirection;
use benchup_core::tr;
use benchup_core::{
    Axis, AxisGuide, Camera, DVec2, DVec3, Document, Inference, Model, ObjectKind, Snap, Tool,
    selection,
};
use eframe::egui::{self, Align2, Color32, FontId, Key, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::{collections::BTreeSet, time::Duration};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(inline_js = "
export async function toggleFullscreen() {
    try {
        if (document.fullscreenElement) {
            await document.exitFullscreen();
        } else {
            await document.documentElement.requestFullscreen();
        }
    } catch (error) {
        console.warn(error);
    }
}
")]
extern "C" {
    #[wasm_bindgen(js_name = toggleFullscreen)]
    fn toggle_fullscreen() -> js_sys::Promise;
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = window, js_name = benchupSetTitle)]
    fn set_browser_title(title: &str);
}

fn dv(p: Vec2) -> DVec2 {
    DVec2::new(p.x as f64, p.y as f64)
}
fn pv(p: DVec2) -> Vec2 {
    egui::vec2(p.x as f32, p.y as f32)
}
#[cfg(test)]
fn axis_color(a: Axis) -> Color32 {
    match a {
        Axis::X => Color32::from_rgb(192, 94, 76),
        Axis::Y => Color32::from_rgb(97, 145, 92),
        Axis::Z => Color32::from_rgb(90, 133, 176),
    }
}
fn dot(ui: &mut egui::Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(8., 12.), Sense::hover());
    ui.painter().circle_filled(r.center(), 2.5, color);
}

#[path = "app_menu.rs"]
mod app_menu;
use app_menu::{MenuItemResponse, MenuPress};
#[cfg(not(target_arch = "wasm32"))]
#[path = "app_updates.rs"]
mod app_updates;
#[path = "arc_tool.rs"]
mod arc_tool;
#[path = "construction_guides.rs"]
mod construction_guides;
#[path = "chain_inspector.rs"]
mod chain_inspector;
#[path = "chain_placing.rs"]
mod chain_placing;
#[path = "lath_editing.rs"]
mod lath_editing;
#[path = "lath_inspector.rs"]
mod lath_inspector;
#[path = "square_tool.rs"]
mod square_tool;
#[path = "compass_tool.rs"]
mod compass_tool;
#[path = "compass_inspector.rs"]
mod compass_inspector;
#[path = "knekt_dialog.rs"]
mod knekt_dialog;
#[path = "clipboard.rs"]
mod clipboard;
#[path = "context_menu.rs"]
mod context_menu;
#[path = "currency.rs"]
mod currency;
#[path = "cnc_stage.rs"]
mod cnc_stage;
#[path = "assembly_stage.rs"]
mod assembly_stage;
#[path = "cut_list_stage.rs"]
mod cut_list_stage;
#[path = "cutting_view.rs"]
mod cutting_view;
#[path = "design_checks.rs"]
mod design_checks;
#[path = "dimension_overlay.rs"]
mod dimension_overlay;
#[path = "display_scene.rs"]
pub(crate) mod display_scene;
#[path = "drawing_groups.rs"]
mod drawing_groups;
#[path = "drawing_inference.rs"]
mod drawing_inference;
#[path = "drawings.rs"]
pub(crate) mod drawings;
#[path = "entity_gizmo.rs"]
mod entity_gizmo;
#[path = "estimate_stage.rs"]
mod estimate_stage;
#[path = "exploded_view.rs"]
mod exploded_view;
#[path = "finish_settings.rs"]
mod finish_settings;
#[path = "grain_direction.rs"]
mod grain_direction;
#[path = "grid.rs"]
mod grid;
#[path = "joinery.rs"]
mod joinery;
#[path = "joinery_stage.rs"]
mod joinery_stage;
#[path = "material_tools.rs"]
mod material_tools;
#[path = "materials_sidebar.rs"]
mod materials_sidebar;
#[path = "measurement_tools.rs"]
mod measurement_tools;
#[path = "move_tool.rs"]
mod move_tool;
#[path = "offset_tool.rs"]
mod offset_tool;
#[path = "plan_stage.rs"]
mod plan_stage;
#[path = "precision.rs"]
mod precision;
#[path = "printer_volume.rs"]
mod printer_volume;
#[path = "project_start.rs"]
mod project_start;
#[path = "projects.rs"]
mod projects;
#[path = "rotate_tool.rs"]
mod rotate_tool;
#[path = "router.rs"]
mod router;
#[path = "drill.rs"]
mod drill;
#[path = "drill_grid.rs"]
mod drill_grid;
#[path = "scale_tool.rs"]
mod scale_tool;
#[path = "section_gizmo.rs"]
mod section_gizmo;
#[path = "selection_dimensions.rs"]
mod selection_dimensions;
#[path = "shaping_stage.rs"]
mod shaping_stage;
#[path = "sketch_tool.rs"]
mod sketch_tool;
#[path = "surface_appearance.rs"]
pub(crate) mod surface_appearance;
#[cfg(not(target_arch = "wasm32"))]
#[path = "viewport_benchmark.rs"]
pub(crate) mod viewport_benchmark;
#[path = "wood_glue.rs"]
mod wood_glue;

#[cfg(target_arch = "wasm32")]
#[path = "web_viewport_benchmark.rs"]
mod web_viewport_benchmark;

#[path = "agent_catalog.rs"]
mod agent_catalog;
#[path = "agent_workshop.rs"]
mod agent_workshop;
#[path = "agent_link.rs"]
mod agent_link;
#[path = "credentials.rs"]
mod credentials;
#[path = "export_scale.rs"]
mod export_scale;
#[path = "face_svg.rs"]
mod face_svg;
#[path = "fasteners.rs"]
mod fasteners;
#[path = "pdf_export.rs"]
mod pdf_export;
#[path = "screenshot_dialog.rs"]
pub(crate) mod screenshot_dialog;
#[path = "searchable_selector.rs"]
mod searchable_selector;
#[path = "settings.rs"]
mod settings;
#[path = "settings_ui.rs"]
mod settings_ui;
#[path = "sharing.rs"]
mod sharing;
#[path = "shortcut_input.rs"]
mod shortcut_input;
#[path = "shortcuts.rs"]
mod shortcuts;
#[path = "sidebar.rs"]
mod sidebar;
use sidebar::PartsGrouping;
#[path = "workshop_controls.rs"]
mod workshop_controls;
pub(crate) use sidebar::{modal_size, remember_modal_size};
#[path = "image_tools.rs"]
mod image_tools;
use image_tools::upright_corners;
#[path = "selection_click.rs"]
mod selection_click;
#[path = "selection_measurements.rs"]
mod selection_measurements;
#[path = "selection_toolbar.rs"]
mod selection_toolbar;
#[path = "solid_tools.rs"]
mod solid_tools;
#[path = "space_mouse.rs"]
mod space_mouse;
#[path = "stock_settings.rs"]
mod stock_settings;
#[path = "tag_menu.rs"]
mod tag_menu;
#[path = "parametric.rs"]
mod parametric;
#[path = "text_tools.rs"]
mod text_tools;
#[path = "time_estimates.rs"]
mod time_estimates;
#[path = "tool_rail.rs"]
mod tool_rail;
#[path = "viewports.rs"]
mod viewports;
#[path = "walk.rs"]
mod walk;
use context_menu::ContextAction;
use move_tool::{CopyArray, MoveCopy};

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
enum MainSection {
    #[default]
    Design,
    Joinery,
    Shaping,
    Assembly,
    CutList,
    Cnc,
    Estimate,
    Plan,
    Drawings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum JoineryScope {
    #[default]
    EditContext,
    Assembly,
}

impl MainSection {
    const NUMBERED: [Self; 4] = [Self::Design, Self::Joinery, Self::Shaping, Self::Assembly];
    const PLANNING: [Self; 4] = [Self::CutList, Self::Estimate, Self::Drawings, Self::Cnc];
    const BADGE_SIZE: f32 = 20.;

    fn label(self) -> &'static str {
        match self {
            Self::Design => tr!("app.main_section.design"),
            Self::Joinery => tr!("app.main_section.joinery"),
            Self::Shaping => tr!("app.main_section.shaping"),
            Self::Assembly => tr!("drawings.assembly"),
            Self::CutList => tr!("app.main_section.cut_list"),
            Self::Cnc => tr!("cnc.title"),
            Self::Estimate => tr!("time_estimates.estimate"),
            Self::Plan => tr!("app.main_section.plan"),
            Self::Drawings => tr!("app.main_section.drawings"),
        }
    }

    fn selection_key(self) -> &'static str {
        match self {
            Self::Design => "design",
            Self::Joinery => "joinery",
            Self::Shaping => "shaping",
            Self::Assembly => "assembly",
            Self::CutList => "cut_list",
            Self::Cnc => "cnc",
            Self::Estimate => "estimate",
            Self::Plan => "plan",
            Self::Drawings => "drawings",
        }
    }

    fn has_viewport(self) -> bool {
        self.has_modeling_tools() || self == Self::Assembly
    }

    fn has_modeling_tools(self) -> bool {
        matches!(self, Self::Design | Self::Joinery | Self::Shaping)
    }

    fn joinery_scope(self, model: &Model) -> JoineryScope {
        // Both stages show the finished parts even while a board is open for editing.
        if matches!(self, Self::Shaping | Self::Assembly) && model.edit_context.is_some() {
            JoineryScope::Assembly
        } else {
            JoineryScope::EditContext
        }
    }

    fn icon(self) -> Option<&'static str> {
        match self {
            Self::CutList => Some("cut_list"),
            Self::Cnc => Some("router"),
            Self::Estimate => Some("receipt"),
            Self::Plan => Some("plan_list"),
            Self::Drawings => Some("printer"),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum PaintTarget {
    #[default]
    Face,
    Group,
    Material,
}

const MIN_INSPECTOR_WIDTH: f32 = 260.;
const MAX_INSPECTOR_WIDTH: f32 = 2000.;
const EMPTY_INSPECTOR_WIDTH: f32 = 24.;
const APP_BAR_HEIGHT: f32 = 56.;
const APP_BAR_ICON_SIZE: f32 = 28.;
const APP_BAR_MARGIN: egui::Margin = egui::Margin::symmetric(18, 7);
const COMPASS_SCALE: f32 = 1.3;
const COMPASS_RADIUS: f32 = 32. * COMPASS_SCALE;
const COMPASS_TIP_RADIUS: f32 = 7. * COMPASS_SCALE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CompassAxis {
    axis: Axis,
    negative: bool,
}

impl CompassAxis {
    fn direction(self) -> DVec3 {
        self.axis.vector() * if self.negative { -1. } else { 1. }
    }

    fn label(self) -> &'static str {
        match (self.axis, self.negative) {
            (Axis::X, false) => "X",
            (Axis::Y, false) => "Y",
            (Axis::Z, false) => "Z",
            (Axis::X, true) => "−X",
            (Axis::Y, true) => "−Y",
            (Axis::Z, true) => "−Z",
        }
    }
}

enum GestureKind {
    Compass { pivot: Option<DVec3>, dragged: bool },
    Navigate { pivot: Option<DVec3> },
    /// Left drag while Space was held.
    Pan,
    DrawingNavigate,
    Select { additive: bool },
    Line,
    Shape,
    Image { started: bool },
    Freehand { paused: bool },
    Modeling,
    GrainDirection,
    WoodGlue,
    Router,
    Clean,
    Solid,
    Measure,
    LathPin,
    Paste,
    Erase { ids: BTreeSet<u64> },
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct GeometryClipboard {
    model: Model,
    anchor: DVec3,
}
struct PastePreview {
    clipboard: GeometryClipboard,
    point: DVec3,
}
/// Holding Space longer than this without clicking is not a tap.
const SPACE_TAP_SECONDS: f64 = 0.5;

/// Space held to pan with the left button.
#[derive(Clone, Copy)]
struct PanKey {
    pressed_at: f64,
    /// A button was pressed while Space was held, so its release is not a tap.
    used: bool,
}
struct Gesture {
    button: egui::PointerButton,
    start: Pos2,
    last: Pos2,
    kind: GestureKind,
}

struct Modeling {
    base: Model,
    entities: BTreeSet<u64>,
    face: Option<u64>,
    anchor: DVec3,
    offset: Option<offset_tool::Offset>,
    pixel: Pos2,
    pointer: Pos2,
    center: DVec3,
    scale_constraint: Option<AxisConstraint>,
    scale_grip: Option<scale_tool::Grip>,
    scale_bounds: Option<(DVec3, DVec3)>,
    scale_preview: Option<benchup_core::modeling::ScalePreview>,
    preview_scale: Option<(DVec3, f64, Option<AxisConstraint>)>,
    scale_input: Option<scale_tool::Input>,
    gpu_scale: Option<DVec3>,
    rotation: Option<rotate_tool::Rotation>,
    direction: DVec3,
    // Keep Push/Pull's original normal when switching or clearing axis locks.
    unlocked_direction: DVec3,
    pull_depth: f64,
    guides: Vec<AxisGuide>,
    value: f64,
    copy: bool,
    keep_starting_face: bool,
    preview: Option<Model>,
    move_snap: Option<benchup_core::inference::MoveSnapCache>,
    snap_excluded: BTreeSet<u64>,
    move_preview: Option<benchup_core::modeling::MovePreview>,
    /// Copies placed over their source, moved in place while dragging.
    copy_preview: Option<Option<(Model, benchup_core::modeling::MovePreview)>>,
    preview_delta: Option<DVec3>,
    snap: Option<Snap>,
    error: Option<&'static str>,
}

struct Drawing {
    origin: DVec3,
    surface_normal: DVec3,
    on_surface: bool,
    normal: DVec3,
    u: DVec3,
    v: DVec3,
    points: Vec<DVec3>,
    arc_end: Option<DVec3>,
    sketch: Option<sketch_tool::ThicknessChoice>,
}

impl Drawing {
    fn set_normal(&mut self, normal: DVec3) {
        let u = (DVec3::X - normal * normal.x)
            .try_normalize()
            .unwrap_or(DVec3::Y);
        self.normal = normal;
        self.u = u;
        self.v = normal.cross(u);
    }

    fn set_lock(&mut self, lock: Option<Axis>) {
        let normal = lock.map(Axis::vector).unwrap_or(self.surface_normal);
        if normal == self.normal {
            return;
        }
        let (u, v) = (self.u, self.v);
        self.set_normal(normal);
        // Preserve a sampled stroke's size and shape when changing its plane.
        for point in &mut self.points {
            let delta = *point - self.origin;
            *point = self.origin + self.u * delta.dot(u) + self.v * delta.dot(v);
        }
    }

    fn align_to(&mut self, point: DVec3, eye: DVec3) {
        let delta = point - self.origin;
        if delta.dot(self.normal).abs() < 1e-6 {
            return;
        }
        let Some(direction) = delta.try_normalize() else {
            return;
        };
        let view = (eye - self.origin).normalize();
        // Prefer a world plane containing both points. For a vertical radius,
        // choose the plane that faces the camera rather than one seen edge-on.
        let normal = [DVec3::X, DVec3::Y, DVec3::Z]
            .into_iter()
            .filter(|normal| delta.dot(*normal).abs() < 1e-6)
            .max_by(|a, b| a.dot(view).abs().total_cmp(&b.dot(view).abs()))
            .or_else(|| {
                // A tilted target still needs an exact, planar shape. Keep the
                // normal as close to the starting orientation as possible.
                let projected =
                    self.surface_normal - direction * self.surface_normal.dot(direction);
                (projected.length_squared() > 1e-12).then(|| projected.normalize())
            })
            .or_else(|| {
                let projected = view - direction * view.dot(direction);
                (projected.length_squared() > 1e-12).then(|| projected.normalize())
            })
            .unwrap_or_else(|| direction.cross(DVec3::X).normalize());
        let normal = if normal.dot(self.normal) < 0. {
            -normal
        } else {
            normal
        };
        // Automatic inference changes the working plane, never earlier samples.
        self.set_normal(normal);
    }
}

struct ObjectCreation {
    component: bool,
    name: String,
}

#[derive(Clone, Copy)]
struct RailSeparatorDrag(usize);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NoticePlacement {
    BelowControls,
    Center,
}

#[derive(Debug)]
struct ViewportNotice {
    text: String,
    until: f64,
    placement: NoticePlacement,
}

pub struct BenchUpApp {
    scale_cage: scale_tool::Cage,
    #[cfg(not(target_arch = "wasm32"))]
    viewport_benchmark: Option<viewport_benchmark::Benchmark>,
    account: crate::account::Account,
    joinery_geometry: joinery::GeometryCache,
    joinery: joinery::Preferences,
    joinery_dialog: joinery::Dialog,
    router: router::Preferences,
    profile_dialog: Option<router::library::Dialog>,
    router_editor: router::Editor,
    fasteners: fasteners::Preferences,
    fastener_dialog: fasteners::Dialog,
    sharing: sharing::Sharing,
    agent_link: agent_link::AgentLink,
    #[cfg(not(target_arch = "wasm32"))]
    updates: crate::updates::Updater,
    doc: Document,
    /// Bumped whenever another project is opened (new, open, recovery, a
    /// different shared project), so waiting agent calls can tell. A
    /// collaborator's revision of the open project does not bump it.
    doc_epoch: u64,
    project: projects::Project,
    main_section: MainSection,
    // An automatic fallback on an empty project isn't a new section preference.
    deferred_section: Option<MainSection>,
    section_selection_dirty: bool,
    pending_theme: Option<egui::Theme>,
    screenshot: screenshot_dialog::ScreenshotDialog,
    screenshot_gpu: Option<(eframe::wgpu::Device, eframe::wgpu::Queue)>,
    tool: Tool,
    walk: walk::Walk,
    space_mouse: space_mouse::SpaceMouse,
    drawing_tool: Tool,
    tool_rail_order: Vec<Tool>,
    rail_groups: Vec<tool_rail::RailGroup>,
    // Boundaries between tool slots, including before the first and after the last.
    tool_rail_separators: Vec<usize>,
    measurement_tool: Tool,
    solid_tool: Tool,
    advanced_tool: Tool,
    solid_first: Option<u64>,
    solid_volume_cache: solid_tools::VolumeCache,
    selection_measurements: selection_measurements::Cache,
    flip_hover: Option<Axis>,
    drawing: Option<Drawing>,
    images: image_tools::State,
    polygon_sides: usize,
    selected: BTreeSet<u64>,
    selection_click: Option<selection_click::Click>,
    constraint_point: Option<(u64, u64)>,
    picked_part_primitive: Option<(u64, u64)>,
    pending_relation: Option<parametric::RelationPick>,
    hover: Option<u64>,
    outliner_hover: BTreeSet<u64>,
    history_preview: Option<Model>,
    selection_toolbar: selection_toolbar::SelectionToolbar,
    selection_dimensions: selection_dimensions::Cache,
    outliner_anchor: Option<u64>,
    outliner_filter: String,
    shaping_filter: String,
    sharp_edges_filter: String,
    shaping_lists: shaping_stage::ShapingLists,
    parts_grouping: PartsGrouping,
    outliner_cache: sidebar::OutlinerCache,
    focus_outliner_search: bool,
    pending_viewport_action: Option<ContextAction>,
    line_start: Option<DVec3>,
    grain_anchor: Option<grain_direction::Anchor>,
    line_group: Option<u64>,
    snap: Option<Snap>,
    snap_to_grid: bool,
    snap_to_guide: bool,
    snap_to_edge: bool,
    snap_to_measurements: bool,
    snap_to_face: bool,
    snap_to_face_center: bool,
    snap_only_visible: bool,
    drawing_reference: Option<drawing_inference::DrawingReference>,
    drawing_guide: Option<AxisGuide>,
    drawing_axis_guides: Vec<AxisGuide>,
    drawing_projection: Option<(DVec3, DVec3)>,
    lock: Option<Axis>,
    second_lock: Option<Axis>,
    length_input: String,
    /// Rectangle typing goes to height instead of width (toggled with Tab).
    rect_height_active: bool,
    /// After Tab, the active rectangle field is selected: typing replaces it.
    rect_field_selected: bool,
    modeling: Option<Modeling>,
    push_pull_new_faces: bool,
    push_pull_modifier_down: bool,
    move_copy: bool,
    move_modifier_down: bool,
    last_move_copy: Option<MoveCopy>,
    measurement: Option<measurement_tools::Measurement>,
    create_guides: bool,
    /// What the next chain carries and shows.
    /// Whether lines drawn with Measure show marks between their two points.
    guide_marks: bool,
    chain_settings: benchup_core::ChainSettings,
    chain_fit_cache: Option<chain_inspector::FitCache>,
    chain_placing: Option<chain_placing::ChainPlacing>,
    chain_timbers: chain_placing::ChainTimberSettings,
    lath_settings: lath_editing::LathSettings,
    /// The pin chosen on a lath, and the one the pointer holds.
    lath_pin: Option<(u64, usize)>,
    lath_drag: Option<lath_editing::LathDrag>,
    /// The lath end that waits for a line to follow; true for the last end.
    lath_end_pick: Option<(u64, bool)>,
    lath_cache: Option<lath_inspector::LathCache>,
    square_settings: square_tool::SquareSettings,
    /// The bevel being drawn leans towards its start.
    square_back: bool,
    compass_settings: compass_tool::CompassSettings,
    /// What the compass is set at; not remembered.
    compass_radius: Option<f64>,
    knekt_settings: benchup_core::KnektSettings,
    knekt_draft: Option<benchup_core::KnektSettings>,
    knekt_offer: Option<knekt_dialog::KnektOffer>,
    guide_modifier_down: bool,
    guide_toggle_pending: bool,
    text_editor: Option<text_tools::TextEditor>,
    paint_color: [u8; 3],
    paint_target: PaintTarget,
    gesture: Option<Gesture>,
    section_drag: Option<section_gizmo::SectionDrag>,
    orbit_origin: sidebar::OrbitOrigin,
    setting_orbit_focus: bool,
    drawing_orbit_down: bool,
    drawing_orbit_pivot: Option<DVec3>,
    /// V is held for hover navigation from any tool.
    orbit_key_down: bool,
    /// The held V key has moved the camera, so its release is not a tap.
    orbit_key_moved: bool,
    pan_key: Option<PanKey>,
    /// `pan_key` is held at the pointer event being replayed in the viewport.
    pan_key_down: bool,
    /// Accepted V and Space transitions, replayed in order with this frame's pointer events.
    navigation_key_transitions: Vec<egui::Event>,
    viewport_pointer: Option<Pos2>,
    viewport: Rect,
    touch_zoom: viewports::TouchZoom,
    trackpad_swipe: Option<viewports::TrackpadSwipe>,
    inspection_camera: Option<(u64, Camera)>,
    inspection_separation: f64,
    view_transition: Option<viewports::ViewTransition>,
    display_menu_open: bool,
    display_menu_tab: sidebar::DisplayMenuTab,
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
    inspector: bool,
    inspector_width: f32,
    left_inspector_width: f32,
    inspector_preferences: sidebar::InspectorPreferences,
    time_estimates: time_estimates::Settings,
    joinery_rates: time_estimates::JoineryRates,
    router_rates: time_estimates::RouterRates,
    estimate_pricing: time_estimates::Pricing,
    estimate_operation_allowances: time_estimates::OperationAllowances,
    estimate_category: time_estimates::BreakdownCategory,
    quote_render: time_estimates::QuoteRender,
    quote_options: time_estimates::QuoteOptions,
    estimate_quote: bool,
    finish_product_filters: std::collections::BTreeMap<String, String>,
    stock_material_filter: String,
    material_brush: Option<materials_sidebar::Brush>,
    material_tool: Option<material_tools::MaterialTool>,
    material_grain: material_tools::GrainChoice,
    material_tool_filter: String,
    material_stock_filter: String,
    tool_before_materials: Option<(Tool, PaintTarget)>,
    materials_cache: materials_sidebar::Cache,
    sketch_stock_id: Option<benchup_core::MaterialId>,
    sketch_stock_lock_overrides: std::collections::BTreeMap<
        benchup_core::MaterialId,
        stock_settings::DimensionLockOverrides,
    >,
    wood_type_filters: std::collections::BTreeMap<String, String>,
    estimate_cache: time_estimates::EstimateCache,
    inspector_order: [sidebar::InspectorSection; sidebar::InspectorSection::COUNT],
    inspector_layout: sidebar::InspectorLayout,
    drawings: drawings::State,
    drawings_sidebar: sidebar::SidebarLayout<drawings::Section>,
    /// The Cut list stage's sidebars, docked like Design's but laid out separately.
    plan_sidebar: sidebar::SidebarLayout<plan_stage::Section>,
    plan_options: plan_stage::Preferences,
    assembly: assembly_stage::State,
    assembly_sidebar: sidebar::SidebarLayout<assembly_stage::Section>,
    cnc_sidebar: sidebar::SidebarLayout<cnc_stage::Section>,
    cnc_angles: Option<[f64; 2]>,
    cnc_selection: bool,
    cnc_options: cnc_stage::Preferences,
    cnc_cache: Option<cnc_stage::Cache>,
    cut_list_sidebar: sidebar::SidebarLayout<cut_list_stage::CutListSection>,
    estimate_sidebar: sidebar::SidebarLayout<estimate_stage::Section>,
    joinery_sidebar: sidebar::SidebarLayout<joinery_stage::JoinerySection>,
    checks: design_checks::State,
    checks_sidebar: sidebar::SidebarLayout<design_checks::Section>,
    shaping_sidebar: sidebar::SidebarLayout<shaping_stage::ShapingSection>,
    component_filter: String,
    new_tag_name: String,
    tag_rename: Option<(u64, String)>,
    help: bool,
    settings_open: bool,
    material_confirmation: Option<stock_settings::MaterialConfirmation>,
    general_settings: settings::GeneralSettings,
    about: bool,
    release_notes: crate::release_notes::ReleaseNotes,
    shortcut_filter: String,
    notice: Option<ViewportNotice>,
    dirty_since: Option<f64>,
    /// The view moved since the last autosave. Navigation must not rewrite the
    /// project on every pause, so this is only flushed with the next real save.
    camera_unsaved: bool,
    save_error: Option<String>,
    storage_recovery: bool,
    gpu_ready: bool,
    software_adapter: bool,
    entity_cache: renderer::EntityCache,
    face_cache: renderer::FaceCache,
    scene_cache: renderer::SceneCache,
    constraint_badges: parametric::Badges,
    relationships: Option<Box<parametric::Relationships>>,
    relation_overlay: Option<Box<parametric::RelationOverlay>>,
    drill_overlay: Box<renderer::SceneCache>,
    drill_preview_key: Option<Box<drill::PreviewKey>>,
    document_model: renderer::ModelSnapshot,
    document_model_frame: Option<u64>,
    document_model_dirty: bool,
    ui_frame: Option<u64>,
    exploded_pose: exploded_view::Pose,
    render_model: renderer::ModelSnapshot,
    shadow_cache: crate::shadows::ShadowCache,
    section_cache: display_scene::SectionCache,
    picking_cache: crate::picking::PickingCache,
    // Rendering consumes machined/preview geometry. Input queries consume the
    // source document. Keep both sets alive instead of alternately invalidating
    // their triangulation, BVH and the shadow cache on every pointer event.
    render_face_cache: renderer::FaceCache,
    group_marker_cache: renderer::GroupMarkerCache,
    render_entity_cache: renderer::EntityCache,
    render_picking_cache: crate::picking::PickingCache,
    #[cfg(test)]
    picking_preparations: usize,
    paste_face_cache: renderer::FaceCache,
    clipboard: Option<GeometryClipboard>,
    paste_preview: Option<PastePreview>,
    context_position: Option<Pos2>,
    context_face: Option<(u64, face_svg::Target)>,
    object_creation: Option<ObjectCreation>,
    object_rename: Option<(u64, String)>,
}

impl BenchUpApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply(&cc.egui_ctx);
        restore_preference(&cc.egui_ctx, cc.storage);
        let (doc, error, no_saved_document) = match storage::load() {
            Ok(None) => (Document::default(), None, true),
            Ok(Some(doc)) => (doc, None, false),
            Err(e) => (Document::default(), Some(e), false),
        };
        let mut app = Self::with_document(doc, error, renderer::install(cc));
        app.software_adapter = cc.wgpu_render_state.as_ref().is_some_and(|state|
            state.adapter.get_info().device_type == eframe::wgpu::DeviceType::Cpu);
        app.screenshot_gpu = cc
            .wgpu_render_state
            .as_ref()
            .map(|state| (state.device.clone(), state.queue.clone()));
        app.restore_startup_preferences(&cc.egui_ctx, cc.storage, no_saved_document);
        app.account.start(&cc.egui_ctx);
        app.open_shared_startup(&cc.egui_ctx);
        #[cfg(not(target_arch = "wasm32"))]
        crate::desktop_files::initialize();
        #[cfg(not(target_arch = "wasm32"))]
        let app = {
            let mut app = app;
            app.updates = crate::updates::Updater::new(&cc.egui_ctx);
            match crate::updates::Resume::take(&app.doc) {
                Ok(Some(resume)) => {
                    app.project.path = resume.path;
                    app.project.modified = resume.modified;
                }
                Ok(None) => {}
                Err(error) => {
                    app.updates.error = Some(tr!(
                        "app.could_not_restore_the_project_file_location_after",
                        error = error,
                    ))
                }
            }
            app
        };
        #[cfg(not(target_arch = "wasm32"))]
        let app = {
            let mut app = app;
            app.viewport_benchmark = viewport_benchmark::Benchmark::from_environment(&mut app);
            app
        };
        app
    }
    fn with_document(mut doc: Document, error: Option<String>, gpu_ready: bool) -> Self {
        let selected = Self::restore_document_selection(&mut doc);
        let geometry_snapping = doc.snap_to_geometry;
        let recovery = error.is_some();
        let modified = doc.drawings != Default::default()
            || doc.model != Model::default()
            || doc.name != Document::default().name
            || doc.camera != Camera::default()
            || !doc.snap_to_geometry
            || !doc.snap_to_axes
            || doc.display != benchup_core::DisplaySettings::default();
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            viewport_benchmark: None,
            #[cfg(not(target_arch = "wasm32"))]
            updates: crate::updates::Updater::default(),
            account: Default::default(),
            joinery_geometry: Default::default(),
            joinery: Default::default(),
            joinery_dialog: Default::default(),
            router: Default::default(),
            profile_dialog: None,
            router_editor: Default::default(),
            fasteners: Default::default(),
            fastener_dialog: Default::default(),
            sharing: Default::default(),
            agent_link: Default::default(),
            doc_epoch: 0,
            doc,
            project: projects::Project {
                modified,
                ..Default::default()
            },
            main_section: MainSection::default(),
            deferred_section: None,
            section_selection_dirty: false,
            pending_theme: None,
            screenshot: screenshot_dialog::ScreenshotDialog::default(),
            screenshot_gpu: None,
            tool: Tool::Select,
            walk: walk::Walk::default(),
            space_mouse: Default::default(),
            drawing_tool: Tool::Line,
            tool_rail_order: Tool::RAIL.to_vec(),
            rail_groups: tool_rail::default_groups(Tool::Line, Tool::Scale),
            tool_rail_separators: tool_rail::DEFAULT_SEPARATORS.to_vec(),
            measurement_tool: Tool::Dimensions,
            solid_tool: Tool::Union,
            advanced_tool: Tool::Scale,
            solid_first: None,
            solid_volume_cache: Default::default(),
            selection_measurements: Default::default(),
            flip_hover: None,
            drawing: None,
            images: Default::default(),
            polygon_sides: 6,
            selected,
            selection_click: None,
            constraint_point: None,
            picked_part_primitive: None,
            pending_relation: None,
            hover: None,
            outliner_hover: BTreeSet::new(),
            history_preview: None,
            selection_toolbar: Default::default(),
            selection_dimensions: Default::default(),
            outliner_anchor: None,
            outliner_filter: String::new(),
            shaping_filter: String::new(),
            sharp_edges_filter: String::new(),
            shaping_lists: Default::default(),
            parts_grouping: PartsGrouping::Shape,
            outliner_cache: Default::default(),
            focus_outliner_search: false,
            pending_viewport_action: None,
            line_start: None,
            grain_anchor: None,
            line_group: None,
            snap: None,
            snap_to_grid: false,
            snap_to_guide: geometry_snapping,
            snap_to_edge: geometry_snapping,
            snap_to_measurements: false,
            snap_to_face: geometry_snapping,
            snap_to_face_center: geometry_snapping,
            snap_only_visible: false,
            drawing_reference: None,
            drawing_guide: None,
            drawing_axis_guides: vec![],
            drawing_projection: None,
            lock: None,
            second_lock: None,
            length_input: String::new(),
            rect_height_active: false,
            rect_field_selected: false,
            modeling: None,
            push_pull_new_faces: false,
            push_pull_modifier_down: false,
            move_copy: false,
            move_modifier_down: false,
            last_move_copy: None,
            measurement: None,
            create_guides: true,
            guide_marks: false,
            chain_settings: Default::default(),
            chain_fit_cache: None,
            chain_placing: None,
            chain_timbers: Default::default(),
            lath_settings: Default::default(),
            lath_pin: None,
            lath_drag: None,
            lath_end_pick: None,
            lath_cache: None,
            square_settings: Default::default(),
            square_back: false,
            compass_settings: Default::default(),
            compass_radius: None,
            knekt_settings: Default::default(),
            knekt_draft: None,
            knekt_offer: None,
            guide_modifier_down: false,
            guide_toggle_pending: false,
            text_editor: None,
            paint_color: [195, 96, 67],
            paint_target: PaintTarget::default(),
            gesture: None,
            section_drag: None,
            orbit_origin: Default::default(),
            setting_orbit_focus: false,
            drawing_orbit_down: false,
            drawing_orbit_pivot: None,
            orbit_key_down: false,
            orbit_key_moved: false,
            pan_key: None,
            pan_key_down: false,
            navigation_key_transitions: Vec::new(),
            viewport_pointer: None,
            viewport: Rect::NOTHING,
            touch_zoom: Default::default(),
            trackpad_swipe: None,
            inspection_camera: None,
            inspection_separation: 1.,
            view_transition: None,
            display_menu_open: false,
            display_menu_tab: Default::default(),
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
            inspector: true,
            inspector_width: 300.,
            left_inspector_width: 300.,
            inspector_preferences: sidebar::InspectorPreferences::default(),
            time_estimates: Default::default(),
            joinery_rates: Default::default(),
            router_rates: Default::default(),
            estimate_pricing: Default::default(),
            estimate_operation_allowances: Default::default(),
            estimate_category: Default::default(),
            quote_render: Default::default(),
            quote_options: Default::default(),
            estimate_quote: false,
            finish_product_filters: Default::default(),
            stock_material_filter: String::new(),
            material_brush: None,
            material_tool: None,
            material_grain: Default::default(),
            material_tool_filter: String::new(),
            material_stock_filter: String::new(),
            tool_before_materials: None,
            materials_cache: Default::default(),
            sketch_stock_id: None,
            sketch_stock_lock_overrides: Default::default(),
            wood_type_filters: Default::default(),
            estimate_cache: Default::default(),
            inspector_order: sidebar::InspectorSection::ALL,
            inspector_layout: sidebar::InspectorLayout::default(),
            drawings: Default::default(),
            drawings_sidebar: Default::default(),
            plan_sidebar: Default::default(),
            plan_options: Default::default(),
            assembly: Default::default(),
            assembly_sidebar: Default::default(),
            cnc_sidebar: Default::default(),
            cnc_angles: None,
            cnc_selection: false,
            cnc_options: Default::default(),
            cnc_cache: None,
            cut_list_sidebar: Default::default(),
            estimate_sidebar: Default::default(),
            joinery_sidebar: Default::default(),
            checks: Default::default(),
            checks_sidebar: Default::default(),
            shaping_sidebar: Default::default(),
            component_filter: String::new(),
            new_tag_name: String::new(),
            tag_rename: None,
            help: false,
            settings_open: false,
            material_confirmation: None,
            general_settings: Default::default(),
            about: false,
            release_notes: crate::release_notes::ReleaseNotes::default(),
            shortcut_filter: String::new(),
            notice: error.map(|e| ViewportNotice {
                text: tr!("app.could_not_restore_your_model_a_new_workspace", e = e),
                until: 30.,
                placement: NoticePlacement::BelowControls,
            }),
            dirty_since: None,
            camera_unsaved: false,
            save_error: None,
            storage_recovery: recovery,
            gpu_ready,
            software_adapter: false,
            entity_cache: renderer::EntityCache::default(),
            face_cache: renderer::FaceCache::default(),
            scene_cache: renderer::SceneCache::default(),
            constraint_badges: Default::default(),
            relationships: None,
            relation_overlay: None,
            drill_overlay: Default::default(),
            drill_preview_key: None,
            document_model: renderer::ModelSnapshot::default(),
            document_model_frame: None,
            document_model_dirty: true,
            ui_frame: None,
            exploded_pose: Default::default(),
            render_model: renderer::ModelSnapshot::default(),
            shadow_cache: crate::shadows::ShadowCache::default(),
            section_cache: Default::default(),
            picking_cache: crate::picking::PickingCache::default(),
            render_face_cache: renderer::FaceCache::default(),
            group_marker_cache: Default::default(),
            scale_cage: Default::default(),
            render_entity_cache: renderer::EntityCache::default(),
            render_picking_cache: crate::picking::PickingCache::default(),
            #[cfg(test)]
            picking_preparations: 0,
            paste_face_cache: renderer::FaceCache::default(),
            clipboard: None,
            paste_preview: None,
            context_position: None,
            context_face: None,
            object_creation: None,
            object_rename: None,
        }
    }
    fn changed(&mut self, ctx: &egui::Context) {
        if !self.doc.model.objects.is_empty() {
            self.deferred_section = None;
        }
        self.document_model_frame = None;
        self.document_model_dirty = true;
        self.project.modified = true;
        self.dirty_since = Some(ctx.input(|i| i.time));
        if self.general_settings.autosave {
            ctx.request_repaint_after(Duration::from_millis(550));
        }
    }
    /// Share one validated source snapshot between the inspector and panes.
    /// Geometry edits invalidate it through changed(); direct rendering callers
    /// still validate the actual model once per frame.
    fn refresh_document_snapshot(&mut self, frame: Option<u64>) -> u64 {
        self.document_model.update_scene(&self.doc.model);
        self.document_model_frame = frame;
        self.document_model_dirty = false;
        if self.doc.model.faces.len() >= 1024 {
            self.selection_measurements
                .prime(self.document_model.shared(), self.document_model.revision());
        }
        self.document_model.revision()
    }
    fn document_revision(&mut self, ctx: &egui::Context) -> u64 {
        let frame = ctx.cumulative_frame_nr();
        // Production owns Document privately: committed geometry edits call
        // changed(). Camera and image uniforms, selection and editing scope
        // do not mutate retained scene geometry.
        // Direct render/test callers retain collection-by-collection validation.
        #[cfg(not(test))]
        if self.ui_frame == Some(frame) && !self.document_model_dirty {
            self.document_model_frame = Some(frame);
            return self.document_model.revision();
        }
        if self.document_model_dirty || self.document_model_frame != Some(frame) {
            return self.refresh_document_snapshot(Some(frame));
        }
        self.document_model.revision()
    }
    fn camera_changed(&mut self, ctx: &egui::Context) {
        if self.design_exploded() || (self.checking_design() && self.checks.exploded_model().is_some()) {
            ctx.request_repaint();
            return;
        }
        self.project.modified = true;
        self.camera_unsaved = true;
    }
    /// Cameras and image shader settings do not invalidate retained scene
    /// geometry. The document remains authoritative for their current values.
    fn changed_without_geometry(&mut self, ctx: &egui::Context) {
        let validated_frame = self.document_model_frame;
        let dirty = self.document_model_dirty;
        self.changed(ctx);
        self.document_model_frame = validated_frame;
        self.document_model_dirty = dirty;
    }
    fn say(&mut self, ctx: &egui::Context, text: impl Into<String>) {
        self.say_at(ctx, text, NoticePlacement::BelowControls);
    }
    fn say_at(&mut self, ctx: &egui::Context, text: impl Into<String>, placement: NoticePlacement) {
        self.notice = Some(ViewportNotice {
            text: text.into(),
            until: ctx.input(|i| i.time) + 5.,
            placement,
        });
        ctx.request_repaint_after(Duration::from_secs(5));
    }
    fn set_tool(&mut self, tool: Tool) {
        if tool != Tool::Select && self.relationships.take().is_some() {
            self.variables_menu_open = false;
            self.constraint_badges = Default::default();
        }
        self.pending_relation = None;
        if tool == Tool::Walk && self.main_section != MainSection::Design {
            return;
        }
        if tool == Tool::Clean && self.main_section != MainSection::Shaping {
            return;
        }
        if self.main_section == MainSection::Shaping {
            self.router.drill = false;
            self.router.shaping_clean = tool == Tool::Clean;
        }
        if matches!(tool, Tool::Select | Tool::Orbit | Tool::Clean) {
            match self.main_section {
                MainSection::Joinery => self.joinery.orbit = tool == Tool::Orbit,
                MainSection::Shaping => self.router.shaping_orbit = tool == Tool::Orbit,
                _ => {}
            }
        }
        self.selection_click = None;
        let original_camera = (tool == Tool::Walk).then(|| {
            self.walk
                .original_camera
                .clone()
                .unwrap_or_else(|| self.doc.camera.clone())
        });
        self.walk.reset();
        self.walk.original_camera = original_camera;
        self.drawing_reference = None;
        self.drawing_guide = None;
        self.drawing_axis_guides.clear();
        self.drawing_projection = None;
        self.drawing_orbit_down = false;
        self.drawing_orbit_pivot = None;
        self.hover = None;
        self.solid_first = None;
        self.flip_hover = None;
        if tool.is_solid() {
            self.solid_tool = tool;
        }
        self.move_copy = false;
        self.last_move_copy = None;
        self.measurement = None;
        self.chain_placing = None;
        self.lath_pin = None;
        self.lath_drag = None;
        self.lath_end_pick = None;
        self.text_editor = None;
        if tool == Tool::Router {
            self.inspector = true;
            self.router_editor.reveal = true;
            self.fasteners.open = false;
        } else if self.tool == Tool::Router || self.router_editor.active {
            self.router_editor = Default::default();
        }
        self.tool = tool;
        if !self.main_section.has_navigation_rail()
            && let Some(group) = self
                .rail_groups
                .iter_mut()
                .find(|g| g.members.contains(&tool))
        {
            group.choice = tool;
        }
        if self.tool_before_materials.is_some()
            && let Some(choice) = material_tools::MaterialTool::from_tool(tool, self.paint_target)
        {
            self.material_tool = Some(choice);
        }
        if Tool::DRAWING.contains(&tool) {
            self.drawing_tool = tool;
        }
        if Tool::MEASUREMENT_MENU.contains(&tool) {
            self.measurement_tool = tool;
        }
        if tool.is_advanced() {
            self.advanced_tool = tool;
        }
        self.drawing = None;
        if tool == Tool::Paint && self.tool_before_materials.is_none() {
            self.inspector = true;
        }
        self.modeling = None;
        self.line_start = None;
        self.grain_anchor = None;
        self.line_group = None;
        self.snap = None;
        self.reset_axis_locks_after_action();
        self.length_input.clear();
        self.gesture = None;
        self.paste_preview = None;
    }
    fn part_edit_mode_available(&self) -> bool {
        self.main_section != MainSection::Joinery
    }
    fn enter_object(&mut self, id: u64, ctx: &egui::Context) {
        if !self.part_edit_mode_available() {
            return;
        }
        if self.doc.model.enter_object(id) {
            self.outliner_anchor = None;
            self.set_tool(Tool::Select);
            self.selected.clear();
            self.hover = None;
            self.notice = None;
            ctx.request_repaint();
        } else if self.doc.model.is_locked(id) {
            self.say(ctx, tr!("app.unlock_the_object_before_opening_it"));
        }
    }
    fn navigate_context(&mut self, context: Option<u64>, ctx: &egui::Context) {
        self.outliner_anchor = None;
        self.doc.model.edit_context = context;
        self.set_tool(Tool::Select);
        self.selected.clear();
        self.hover = None;
        self.notice = None;
        ctx.request_repaint();
    }
    fn close_edit_context(&mut self, ctx: &egui::Context) {
        let parent = self
            .doc
            .model
            .edit_context
            .and_then(|id| self.doc.model.parent(id));
        self.navigate_context(parent, ctx);
    }
    fn finish_context_state_edit(&mut self, label: &str, before: Model, ctx: &egui::Context) {
        self.finish_context_state_edit_with_selection(label, before, ctx, None);
    }

    fn finish_context_state_edit_with_selection(
        &mut self,
        label: &str,
        before: Model,
        ctx: &egui::Context,
        keep_hidden: Option<u64>,
    ) {
        if let Err(message) = self.doc.model.synchronize_edit_context() {
            self.doc.model = before;
            self.say(ctx, message);
        } else {
            if let Some(id) = keep_hidden {
                self.doc
                    .section_selections
                    .entry(self.main_section.selection_key().into())
                    .or_default()
                    .hidden_in_inspector
                    .insert(id);
                self.section_selection_dirty = true;
            }
            self.finish_edit(label, before, ctx);
        }
    }
    fn finish_edit(&mut self, label: &str, before: Model, ctx: &egui::Context) {
        if before != self.doc.model {
            self.commit_changed_edit(label, before, ctx);
        }
    }
    /// Records an edit the caller already knows changed the model, without
    /// comparing the models again. Returns false if it was refused (shared
    /// project without edit access) and rolled back.
    fn commit_changed_edit(&mut self, label: &str, before: Model, ctx: &egui::Context) -> bool {
        if let Err(message) = self.doc.model.resolve_relations(&before)
            .and_then(|_| self.doc.model.validate_constraints()) {
            self.doc.model = before;
            self.say(ctx, message);
            return false;
        }
        if !self.shared_edit_allowed(ctx) {
            self.doc.model = before;
            self.say(ctx, self.shared_edit_block_reason(ctx));
            return false;
        }
        let author = self.current_history_author();
        self.doc.history.record_applied_attributed(
            label,
            before,
            &self.doc.model,
            Some(author),
            Some(sharing::now_timestamp()),
        );
        self.finish_recorded_edit(ctx, true);
        true
    }
    fn finish_recorded_edit(&mut self, ctx: &egui::Context, geometry_changed: bool) {
        self.solid_first = None;
        self.last_move_copy = None;
        self.measurement = None;
        self.modeling = None;
        self.reset_axis_locks_after_action();
        self.prune_inspector_hidden_selections();
        let model = &self.doc.model;
        let kept = self
            .doc
            .section_selections
            .get(self.main_section.selection_key())
            .map(|saved| &saved.hidden_in_inspector);
        self.selected
            .retain(|id| Self::selection_can_restore(model, *id, kept, Some(self.main_section)));
        if geometry_changed {
            self.changed(ctx);
        } else {
            self.changed_without_geometry(ctx);
        }
        self.persist_edit();
    }
    fn history_action_label(&self, redo: bool) -> Option<String> {
        if self.main_section == MainSection::Cnc {
            return self.cnc_history_label(redo);
        }
        if self.main_section == MainSection::Drawings {
            return self.drawing_history_label(redo);
        }
        if redo {
            self.doc.history.redo_label().map(str::to_owned)
        } else {
            self.doc.history.undo_label().map(str::to_owned)
        }
    }
    fn undo(&mut self, ctx: &egui::Context, redo: bool) {
        if self.main_section == MainSection::Cnc {
            self.cnc_undo(ctx, redo);
            return;
        }
        if self.main_section == MainSection::Drawings {
            self.undo_drawing(ctx, redo);
            return;
        }
        let current = self.doc.history.position();
        let target = if redo {
            current + 1
        } else {
            current.saturating_sub(1)
        };
        self.navigate_history(ctx, target);
    }
    fn preview_history(&mut self, target: usize) {
        self.history_preview = None;
        if target == self.doc.history.position() {
            return;
        }
        let mut history = self.doc.history.clone();
        let mut model = self.doc.model.clone();
        if history.seek(&mut model, target) {
            self.history_preview = Some(model);
        }
    }
    fn navigate_history(&mut self, ctx: &egui::Context, target: usize) {
        if !self.shared_edit_allowed(ctx) {
            self.say(ctx, self.shared_edit_block_reason(ctx));
            return;
        }
        self.history_preview = None;
        self.drawing_reference = None;
        self.drawing_guide = None;
        self.drawing_axis_guides.clear();
        self.drawing_projection = None;
        self.solid_first = None;
        self.flip_hover = None;
        self.last_move_copy = None;
        self.measurement = None;
        self.drawing = None;
        self.modeling = None;
        self.gesture = None;
        self.paste_preview = None;
        self.line_start = None;
        self.grain_anchor = None;
        self.line_group = None;
        self.snap = None;
        self.length_input.clear();
        self.lath_pin = None;
        self.lath_drag = None;
        // The lath being shaped stays in hand, so that the next pin can be taken.
        let lath = self.selected_lath().filter(|_| self.tool == Tool::Lath);
        let path = self.doc.model.edit_path();
        let author = self.current_history_author();
        let did = self.doc.history.seek_applied_attributed(
            &mut self.doc.model,
            target,
            Some(author),
            Some(sharing::now_timestamp()),
        );
        if did {
            self.outliner_anchor = None;
            self.doc.model.edit_context = path.into_iter().rev().find(|id| {
                self.doc.model.objects.contains_key(id)
                    && !self.doc.model.is_locked(*id)
                    && !self.doc.model.is_hidden(*id)
            });
            self.selected.clear();
            self.selected.extend(lath.filter(|id| self.doc.model.guides.get(id).is_some_and(|g| g.lath.is_some())
                && self.doc.model.entity_in_context(*id) == Some(*id)));
            self.hover = None;
            self.prune_inspector_hidden_selections();
            self.changed(ctx);
            self.persist_edit();
        }
    }
    fn erase_selected(&mut self, ctx: &egui::Context) {
        let before = self.doc.model.clone();
        self.doc.model.erase(&self.selected);
        self.finish_edit(tr!("app.erase_selection"), before, ctx);
    }
    fn copy_selection(&mut self, ctx: &egui::Context) {
        if self.selected.is_empty() {
            return;
        }
        let model = self.doc.model.copy_entities(&self.selected);
        let Some((lo, hi)) = model.bounds() else {
            return;
        };
        let clipboard = GeometryClipboard {
            model,
            anchor: (lo + hi) * 0.5,
        };
        if let Ok(json) = serde_json::to_string(&clipboard) {
            ctx.copy_text(format!("benchup-geometry-v1\n{json}"));
        }
        self.clipboard = Some(clipboard);
    }
    fn create_object(&mut self, ctx: &egui::Context, component: bool, name: &str) {
        let before = self.doc.model.clone();
        if let Some(id) = self.doc.model.make_object(&self.selected, component, name) {
            self.selected = BTreeSet::from([id]);
            self.set_tool(Tool::Select);
            self.finish_edit(
                if component {
                    tr!("app.create_component")
                } else {
                    tr!("app.make_group")
                },
                before,
                ctx,
            );
        }
    }
    fn paste_at(&mut self, ctx: &egui::Context, clipboard: &GeometryClipboard, offset: DVec3) {
        let before = self.doc.model.clone();
        let selected = self.doc.model.paste_entities(&clipboard.model, offset);
        if selected.is_empty() {
            self.say(
                ctx,
                tr!("app.cannot_paste_this_geometry_here_a_component_cannot"),
            );
            return;
        }
        let previous_selection = std::mem::replace(&mut self.selected, selected);
        if !self.commit_changed_edit(tr!("app.paste"), before, ctx) {
            self.selected = previous_selection;
        }
    }
    fn request_name_input_focus(ctx: &egui::Context, id: egui::Id) {
        ctx.data_mut(|data| data.insert_temp(id.with("focus_name"), true));
    }
    fn focus_name_input(ui: &mut egui::Ui, name: &str, id: egui::Id) {
        // A new window first runs an invisible sizing pass. Wait until the field
        // is visible so that pass cannot discard the initial keyboard focus.
        if ui.is_visible()
            && ui.ctx().data_mut(|data| {
                data.remove_temp::<bool>(id.with("focus_name"))
                    .unwrap_or(false)
            })
        {
            let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::select_all_str(name)));
            state.store(ui.ctx(), id);
            ui.memory_mut(|memory| memory.request_focus(id));
            ui.ctx().request_repaint();
        }
    }
    fn name_input(ui: &mut egui::Ui, name: &mut String, id: egui::Id) -> egui::Response {
        // On the first visible frame, focus before TextEdit reads typed input.
        // The opening click still needs the post-registration focus below.
        if !ui.input(|input| input.pointer.any_pressed() || input.pointer.any_released()) {
            Self::focus_name_input(ui, name, id);
        }
        let response = ui.add(
            egui::TextEdit::singleline(&mut *name)
                .id(id)
                .desired_width(ui.available_width()),
        );
        // Register the widget first: egui can surrender focus while processing
        // the click that opened a previously sized dialog.
        Self::focus_name_input(ui, name, id);
        response
    }
    fn begin_object_creation(&mut self, ctx: &egui::Context, component: bool) {
        if self.selected.is_empty() || self.doc.model.selection_protected(&self.selected) {
            return;
        }
        let name = if component {
            tr!("app.component")
        } else {
            tr!("app.group")
        };
        self.object_creation = Some(ObjectCreation {
            component,
            name: name.into(),
        });
        self.gesture = None;
        Self::request_name_input_focus(ctx, egui::Id::unique("create_object_name"));
    }
    fn object_creation_window(&mut self, ctx: &egui::Context) {
        let Some(ObjectCreation {
            component,
            mut name,
        }) = self.object_creation.take()
        else {
            return;
        };
        let mut create = false;
        let mut cancel = false;
        let response = Modal::new("create_object", 360.).show(ctx, |modal| {
            modal.header(|ui| {
                ui.text_heading(if component {
                    tr!("app.create_component_2")
                } else {
                    tr!("app.make_group_2")
                });
                ui.text_weak(tr!("app.give_your_selection_a_name"));
            });
            modal.body(|ui| {
                ui.text_label(tr!("common.name"));
                let input = Self::name_input(ui, &mut name, egui::Id::unique("create_object_name"));
                create = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if name.len() > 256 {
                    name.truncate(name.floor_char_boundary(256));
                }
            });
            modal.footer(|ui| {
                cancel = ui.button(tr!("common.cancel")).clicked();
                let valid = !name.trim().is_empty();
                create =
                    (primary_button(ui, tr!("common.create"), valid).clicked() || create) && valid;
            });
        });
        if create {
            self.create_object(ctx, component, &name);
        } else if !cancel && !response.should_close() {
            self.object_creation = Some(ObjectCreation { component, name });
        }
    }
    fn new_model(&mut self, ctx: &egui::Context) {
        use sidebar::InspectorSection;

        // Show a three-meter vertical span at the origin, leaving room to
        // work around a typical 1.5 m outdoor bench.
        const WORK_AREA_HEIGHT: f64 = 3.;
        self.start_in_parts(ctx);
        let fov = self.doc.camera.fov;
        let mut doc = Document {
            snap_to_geometry: self.doc.snap_to_geometry,
            snap_to_axes: self.doc.snap_to_axes,
            display: self.doc.display.clone(),
            camera: Camera {
                fov,
                distance: WORK_AREA_HEIGHT * 0.5 / (fov * 0.5).tan(),
                ..Camera::default()
            },
            ..Document::default()
        };
        doc.display.units = self.general_settings.default_units;
        doc.display.face_style = benchup_core::FaceStyle::Materials;
        self.drawings.preferences.initialize_sheets(&mut doc.drawings.sheets);
        self.replace_project(doc, None, ctx);
        self.inspector = true;
        for section in [InspectorSection::EntityInfo, InspectorSection::Joints] {
            sidebar::set_section_open(ctx, section.id(), true);
        }
        ctx.request_repaint();
        self.say_at(ctx, tr!("app.new_project_ready"), NoticePlacement::Center);
    }
    fn fit_viewport_bounds(&mut self, bounds: Option<(DVec3, DVec3)>) {
        let viewport = self.viewport;
        let bottom_inset = self
            .tool_rail_rect(viewport)
            .map_or(0., |rail| f64::from(viewport.bottom() - rail.top()));
        self.doc.camera.fit_with_bottom_inset(
            bounds,
            dv(viewport.size().max(Vec2::splat(1.))),
            bottom_inset,
        );
    }
    fn viewport_model_bounds(&self) -> Option<(DVec3, DVec3)> {
        if self.main_section == MainSection::Assembly {
            return self.assembly.posed_bounds(false);
        }
        self.doc.model.bounds()
    }
    fn fit(&mut self, ctx: &egui::Context) {
        self.fit_viewport_bounds(self.viewport_model_bounds());
        self.camera_changed(ctx);
    }
    fn fit_selection(&mut self, ctx: &egui::Context) -> bool {
        let bounds = if self.main_section == MainSection::Assembly {
            self.assembly.posed_bounds(true)
        } else {
            self.doc.model.selection_bounds(&self.selected)
        };
        let Some(bounds) = bounds else {
            return false;
        };
        self.fit_viewport_bounds(Some(bounds));
        self.camera_changed(ctx);
        true
    }
    /// Keyboard Z: frame the selection, or the whole model when nothing is selected.
    fn fit_selection_or_model(&mut self, ctx: &egui::Context) {
        if self.selected.is_empty() {
            self.fit(ctx);
        } else {
            self.fit_selection(ctx);
        }
    }
    /// Keyboard + and -: zoom about the viewport centre, at the speed of one mouse-wheel notch.
    fn zoom_step(&mut self, ctx: &egui::Context, zoom_in: bool) {
        // One key press is about 15 % of the distance, whatever the wheel speed or reverse setting.
        let speed = self.general_settings.mouse_zoom_speed();
        let step = if zoom_in { 80. } else { -80. } / if speed.abs() > 1e-6 { speed } else { 1. };
        self.zoom_camera_at(step, self.viewport.center());
        self.camera_changed(ctx);
    }
    fn fit_origin(&mut self, ctx: &egui::Context) {
        self.doc.camera.target = DVec3::ZERO;
        self.camera_changed(ctx);
    }
    fn stop_drawing(&mut self) {
        self.drawing_reference = None;
        self.drawing_guide = None;
        self.drawing_axis_guides.clear();
        self.drawing_projection = None;
        self.drawing = None;
        self.gesture = None;
        self.line_start = None;
        self.grain_anchor = None;
        self.line_group = None;
        self.snap = None;
        self.reset_axis_locks_after_action();
        self.length_input.clear();
    }
    fn reset_axis_locks_after_action(&mut self) {
        if self.general_settings.reset_axis_locks_on_action {
            self.lock = None;
            self.second_lock = None;
        }
    }
    fn commit_line(&mut self, ctx: &egui::Context, precise: bool) {
        self.refresh_snap(ctx);
        let Some(start) = self.line_start else {
            return;
        };
        let Some(snap) = self.snap else {
            self.say(ctx, tr!("app.move_over_the_drawing_plane_to_set_a"));
            return;
        };
        let mut end = snap.point;
        if precise && !self.length_input.trim().is_empty() {
            match precision::positive_length(&self.length_input, self.doc.display.units.length) {
                Ok(length) => {
                    let Some(direction) = (end - start).try_normalize() else {
                        self.say(ctx, tr!("app.move_the_pointer_to_choose_a_direction_first"));
                        return;
                    };
                    end = start + direction * length;
                }
                Err(message) => {
                    self.say(ctx, message);
                    return;
                }
            }
        }
        match self.drawn_geometry(&[start, end], self.line_group) {
            Ok((model, group, closed_shape)) => {
                let before = std::mem::replace(&mut self.doc.model, model);
                self.line_group = group;
                if let Some(group) = group {
                    self.selected = BTreeSet::from([group]);
                }
                self.finish_edit(tr!("app.draw_line"), before, ctx);
                if closed_shape {
                    self.stop_drawing();
                    self.prompt_drawn_group_name(ctx, group);
                } else {
                    self.line_start = Some(end);
                    self.length_input.clear();
                    self.refresh_snap(ctx);
                }
            }
            Err(message) => self.say(ctx, message),
        }
    }
    fn begin_drawing(&mut self, pos: Pos2) {
        if self.tool == Tool::Sketch && self.sketch_stock().is_none() {
            return;
        }
        self.update_pointer(pos);
        let Some(snap) = self.snap else { return };
        let ray = self
            .doc
            .camera
            .ray(dv(pos - self.viewport.min), dv(self.viewport.size()));
        let surface = self
            .picking_cache
            .nearest(&self.face_cache, &self.entity_cache, ray, false)
            .and_then(|(id, _, _)| {
                benchup_core::faces::plane(&self.doc.model, &self.doc.model.faces[&id].vertices)
            })
            .filter(|plane| (snap.point - plane.origin).dot(plane.normal).abs() < 1e-6);
        let normal = surface.map_or(DVec3::Z, |plane| plane.normal);
        let u = (DVec3::X - normal * normal.x)
            .try_normalize()
            .unwrap_or(DVec3::Y);
        let mut drawing = Drawing {
            origin: snap.point,
            surface_normal: normal,
            on_surface: surface.is_some(),
            normal,
            u,
            v: normal.cross(u),
            points: vec![snap.point],
            arc_end: None,
            sketch: None,
        };
        drawing.set_lock(self.shape_lock());
        self.drawing = Some(drawing);
        self.update_pointer(pos);
    }
    fn set_axis_lock(&mut self, lock: Option<Axis>, ctx: &egui::Context) {
        if self.sketch_thickness().is_some() {
            return;
        }
        self.lock = lock;
        self.second_lock = None;
        self.refresh_axis_lock(ctx);
    }

    fn plane_lock(&self) -> Option<Axis> {
        let (first, second) = self.lock.zip(self.second_lock)?;
        [Axis::X, Axis::Y, Axis::Z]
            .into_iter()
            .find(|axis| *axis != first && *axis != second)
    }

    fn single_axis_lock(&self) -> Option<Axis> {
        self.lock.filter(|_| self.second_lock.is_none())
    }

    fn axis_constraint(&self) -> Option<AxisConstraint> {
        self.plane_lock()
            .map(AxisConstraint::Plane)
            .or_else(|| self.lock.map(AxisConstraint::Axis))
    }

    fn shape_lock(&self) -> Option<Axis> {
        self.plane_lock().or(self.lock)
    }

    fn pull_direction(&self, normal: DVec3) -> DVec3 {
        match self.axis_constraint() {
            Some(AxisConstraint::Axis(axis)) => axis.vector(),
            Some(constraint) => constraint
                .project(normal)
                .try_normalize()
                .unwrap_or_else(|| self.lock.unwrap().vector()),
            None => normal,
        }
    }

    fn toggle_axis_lock(&mut self, axis: Axis, ctx: &egui::Context) {
        if self.sketch_thickness().is_some() {
            return;
        }
        let previous = (self.lock, self.second_lock);
        if self.lock == Some(axis) {
            self.lock = self.second_lock.take();
        } else if self.second_lock == Some(axis) {
            self.second_lock = None;
        } else if self.lock.is_none() {
            self.lock = Some(axis);
        } else if self.second_lock.is_none() {
            self.second_lock = Some(axis);
        } else {
            self.say(
                ctx,
                tr!("app.unlock_an_axis_before_locking_another_maximum_two"),
            );
            return;
        }
        if let Some(normal) = self.shape_lock().map(Axis::vector)
            && let Some(drawing) = &self.drawing
            && let Some(end) = drawing.arc_end
            && (end - drawing.origin).dot(normal).abs() > 1e-6
        {
            (self.lock, self.second_lock) = previous;
            self.say(ctx, tr!("app.arc_lock_must_contain_endpoints"));
            return;
        }
        self.refresh_axis_lock(ctx);
    }

    fn refresh_axis_lock(&mut self, ctx: &egui::Context) {
        let lock = self.shape_lock();
        if let Some(drawing) = &mut self.drawing {
            drawing.set_lock(lock);
            self.snap = None;
            self.drawing_guide = None;
            self.drawing_axis_guides.clear();
            self.drawing_projection = None;
        }
        if let Some(pos) = ctx
            .input(|i| i.pointer.hover_pos())
            .filter(|pos| {
                self.viewport.contains(*pos)
                    && ctx.layer_id_at(*pos) != Some(viewports::axis_lock_layer_id())
            })
            .or_else(|| {
                self.modeling
                    .as_ref()
                    .filter(|_| {
                        matches!(
                            self.tool,
                            Tool::Move | Tool::Rotate | Tool::Scale | Tool::PushPull | Tool::Offset
                        )
                    })
                    .map(|edit| edit.pointer)
            })
        {
            self.update_pointer(pos);
        }
    }
    fn drawing_snap(&self, pos: Pos2) -> Option<Snap> {
        let drawing = self.drawing.as_ref()?;
        let size = dv(self.viewport.size());
        let pixel = dv(pos - self.viewport.min);
        // Unlocked shapes can acquire targets on any axis; their working plane
        // follows the target. Explicit plane locks reject incompatible targets.
        let inferred = self.infer_snap(
            pos,
            (self.lock.is_none()).then_some(drawing.origin),
            None,
            self.lock.is_none() && self.doc.snap_to_axes,
        );
        if let Some(snap) = inferred.filter(|snap| {
            snap.kind != Inference::Plane
                // An unlocked shape can follow a visible axis off its starting face.
                && !(self.lock.is_none()
                    && matches!(snap.kind, Inference::Axis(_))
                    && drawing.on_surface
                    && (snap.point - drawing.origin).dot(drawing.surface_normal).abs() > 1e-6
                    && !self.picking_cache.visible(
                        &self.face_cache, &self.entity_cache, &self.doc.camera, size, snap.point,
                    ))
                && (self.lock.is_none()
                    || (snap.point - drawing.origin).dot(drawing.normal).abs() < 1e-6)
        }) {
            return Some(snap);
        }
        let ray = self.doc.camera.ray(pixel, size);
        let denominator = ray.direction.dot(drawing.normal);
        if denominator.abs() < 1e-8 {
            return None;
        }
        let t = (drawing.origin - ray.origin).dot(drawing.normal) / denominator;
        if !(0.0..1e7).contains(&t) {
            return None;
        }
        let point = ray.origin + ray.direction * t;
        if self.tool == Tool::Freehand
            && self.doc.snap_to_geometry
            && self.snap_to_edge
            && drawing.points.len() > 2
            && self
                .doc
                .camera
                .project(drawing.origin, size)
                .is_some_and(|p| p.distance(pixel) < 9.)
        {
            return Some(Snap {
                point: drawing.origin,
                kind: Inference::Endpoint,
            });
        }
        Some(Snap {
            point,
            kind: Inference::Plane,
        })
    }
    fn align_drawing_plane(&mut self) {
        if self.lock.is_none()
            && let Some(snap) = self.snap.filter(|snap| snap.kind != Inference::Plane)
            && let Some(drawing) = &mut self.drawing
        {
            if let Some(end) = drawing.arc_end {
                let offset = snap.point - drawing.origin;
                if offset.dot(drawing.normal).abs() > 1e-6
                    && let Some(normal) = (end - drawing.origin).cross(offset).try_normalize()
                {
                    drawing.set_normal(normal);
                }
            } else {
                drawing.align_to(snap.point, self.doc.camera.eye());
            }
        }
    }
    fn drawing_points(&self) -> Vec<DVec3> {
        let mut points = self
            .precise_drawing_points()
            .unwrap_or_else(|_| self.raw_drawing_points());
        if self.tool == Tool::Image {
            for point in &mut points {
                *point += self.images.preferences.offset;
            }
        }
        points
    }
    fn raw_drawing_points(&self) -> Vec<DVec3> {
        if self.tool == Tool::Arc {
            return self.arc_points(false).unwrap_or_else(|_| {
                self.drawing
                    .as_ref()
                    .and_then(|drawing| Some(vec![drawing.origin, drawing.arc_end?]))
                    .unwrap_or_default()
            });
        }
        let Some(drawing) = &self.drawing else {
            return vec![];
        };
        let Some(snap) = self.snap else {
            return drawing.points.clone();
        };
        let origin = drawing.origin;
        let delta = snap.point - origin;
        match self.tool {
            tool if tool.is_rectangle() => {
                let a = drawing.u * delta.dot(drawing.u);
                let b = drawing.v * delta.dot(drawing.v);
                vec![origin, origin + a, origin + a + b, origin + b, origin]
            }
            Tool::Circle | Tool::Polygon => {
                let sides = if self.tool == Tool::Circle {
                    48
                } else {
                    self.polygon_sides
                };
                let tangent = drawing.normal.cross(delta);
                (0..=sides)
                    .map(|i| {
                        let angle = (i % sides) as f64 * std::f64::consts::TAU / sides as f64;
                        origin + delta * angle.cos() + tangent * angle.sin()
                    })
                    .collect()
            }
            Tool::Freehand => {
                let mut points = drawing.points.clone();
                if points.last().is_none_or(|p| p.distance(snap.point) > 1e-7) {
                    points.push(snap.point);
                }
                points
            }
            _ => vec![],
        }
    }
    fn sample_freehand(&mut self, pos: Pos2) {
        if !self.viewport.contains(pos) {
            return;
        }
        self.update_pointer(pos);
        if let (Some(drawing), Some(snap)) = (&mut self.drawing, self.snap) {
            let last = *drawing.points.last().unwrap();
            let far_enough = self
                .doc
                .camera
                .project(last, dv(self.viewport.size()))
                .is_some_and(|p| p.distance(dv(pos - self.viewport.min)) >= 4.);
            if far_enough && last.distance(snap.point) > 1e-7 {
                drawing.points.push(snap.point);
            }
        }
    }
    fn commit_drawing(&mut self, ctx: &egui::Context) {
        let pointer = ctx
            .input(|i| i.pointer.hover_pos())
            .filter(|pos| self.viewport.contains(*pos));
        self.commit_drawing_at(ctx, pointer);
    }

    fn commit_drawing_at(&mut self, ctx: &egui::Context, pointer: Option<Pos2>) {
        if self.tool != Tool::Freehand
            && let Some(pos) = pointer
        {
            self.update_pointer(pos);
        }
        if let Some(choice) = self.sketch_thickness() {
            self.commit_sketch(choice, ctx);
            return;
        }
        if self.tool == Tool::Arc
            && self
                .drawing
                .as_ref()
                .is_some_and(|drawing| drawing.arc_end.is_none())
        {
            self.set_arc_end(ctx);
            return;
        }
        let points = match self.precise_drawing_points() {
            Ok(points) => points,
            Err(message) => {
                self.say(ctx, message);
                return;
            }
        };
        let sketch = if self.tool == Tool::Sketch {
            let Some(rectangle) = self.sketch_rectangle(&points).filter(|r| r.fits) else {
                return;
            };
            Some(rectangle)
        } else {
            None
        };
        let checked_points = sketch
            .as_ref()
            .map_or(points.as_slice(), |r| r.corners.as_slice());
        let flat_rectangle = self.tool.is_rectangle()
            && sketch.as_ref().is_none_or(|r| r.edge_locks == [false; 2])
            && self.length_input.trim().is_empty()
            && checked_points.windows(2).any(|pair| {
                self.doc
                    .camera
                    .segment(pair[0], pair[1], dv(self.viewport.size()))
                    .is_some_and(|(a, b)| a.distance(b) < 1.)
            });
        if checked_points.len() < 2
            || flat_rectangle
            || checked_points
                .windows(2)
                .any(|p| p[0].distance(p[1]) < 1e-7)
        {
            if self.tool == Tool::Freehand {
                self.drawing = None;
            } else {
                self.say(ctx, tr!("app.move_the_pointer_to_give_the_shape_some"));
            }
            return;
        }
        if self.tool == Tool::Sketch {
            self.begin_sketch_thickness(&points, pointer);
            return;
        }
        if self.tool == Tool::Image {
            let corners = upright_corners(
                points[..4].try_into().unwrap(),
                self.doc.camera.right(),
                self.doc.camera.up(),
            );
            if self.choose_reference_image(ctx, corners, None) {
                self.stop_drawing();
            }
            return;
        }
        let (model, group, _) = match self.drawn_geometry(&points, None) {
            Ok(result) => result,
            Err(message) => {
                self.say(ctx, message);
                return;
            }
        };
        let before = std::mem::replace(&mut self.doc.model, model);
        if let Some(group) = group {
            self.selected = BTreeSet::from([group]);
        }
        let action = match self.tool {
            Tool::Rectangle => tr!("app.draw_rectangle"),
            Tool::Circle => tr!("app.draw_circle"),
            Tool::Polygon => tr!("app.draw_polygon"),
            Tool::Freehand => tr!("app.draw_freehand"),
            Tool::Arc => tr!("app.draw_arc"),
            _ => tr!("app.draw_line"),
        };
        self.finish_edit(action, before, ctx);
        self.stop_drawing();
        self.prompt_drawn_group_name(ctx, group);
    }
    // A selected single-face group can be edited without opening its context.
    // Compute once at the start of a pull, rather than scanning geometry per frame.
    // Shared vertices identify the edited shell without including unrelated objects.
    fn push_pull_depth(model: &Model, face: u64, anchor: DVec3, normal: DVec3) -> f64 {
        let mut neighbors = std::collections::BTreeMap::<u64, Vec<u64>>::new();
        for (&id, face) in &model.faces {
            for vertex in face.vertices.iter().chain(face.holes.iter().flatten()) {
                neighbors.entry(*vertex).or_default().push(id);
            }
        }
        let mut pending = vec![face];
        let mut visited = BTreeSet::new();
        let mut vertices = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if !visited.insert(id) {
                continue;
            }
            let face = &model.faces[&id];
            for &vertex in face.vertices.iter().chain(face.holes.iter().flatten()) {
                if vertices.insert(vertex) {
                    pending.extend(neighbors[&vertex].iter().copied());
                }
            }
        }
        vertices
            .into_iter()
            .map(|id| (anchor - model.vertices[&id].position).dot(normal))
            .fold(0., f64::max)
    }

    /// Resulting depth when pushing an already extruded face. `None` for a
    /// fresh face, where it always equals the distance and would repeat it.
    fn push_pull_total(&self, edit: &Modeling, value: f64) -> Option<f64> {
        let total = (edit.pull_depth + value * edit.direction.dot(edit.unlocked_direction)).abs();
        (edit.pull_depth.abs() > 1e-9).then_some(total)
    }

    fn push_pull_readout(&self, edit: &Modeling, value: f64) -> String {
        let units = self.doc.display.units;
        let distance = units.format_length(value);
        match self.push_pull_total(edit, value) {
            Some(total) => format!(
                "{distance} · {}",
                tr!("app.push_pull_total", total = units.format_length(total))
            ),
            None => distance,
        }
    }

    fn selected_modeling_face(&self) -> Option<u64> {
        if !matches!(self.tool, Tool::PushPull | Tool::Offset) || self.selected.len() != 1 {
            return None;
        }
        let group = *self.selected.first()?;
        let model = &self.doc.model;
        if !model.objects.contains_key(&group)
            || model.entity_in_context(group) != Some(group)
            || model.is_locked(group)
            || model.is_hidden(group)
        {
            return None;
        }
        let mut faces = model
            .faces
            .keys()
            .copied()
            .filter(|id| model.entity_in_context(*id) == Some(group));
        let face = faces.next()?;
        (faces.next().is_none() && !model.is_hidden(face) && !model.is_locked(face)).then_some(face)
    }
    fn selection_anchor_snap(&mut self, pos: Pos2) -> Option<Snap> {
        if self.doc.display.guides
            && let Some(id) = selection::pick_guide(
                &self.doc.model,
                &self.doc.camera,
                dv(self.viewport.size()),
                dv(pos - self.viewport.min),
                8.,
            )
            && self.selected.contains(&id)
            && let Some(guide) = self.doc.model.guides.get(&id)
        {
            if let Some((point, exact)) = guide.chain_at(&self.doc.camera, dv(self.viewport.size()), dv(pos - self.viewport.min), 8., |_| true) {
                return Some(Snap { point, kind: if exact { Inference::GuidePoint } else { Inference::OnGuide } });
            }
            let ray = self
                .doc
                .camera
                .ray(dv(pos - self.viewport.min), dv(self.viewport.size()));
            let point = guide
                .direction
                .and_then(|direction| ray.axis(guide.origin, direction))
                .unwrap_or(guide.origin);
            return Some(Snap {
                point,
                kind: if guide.direction.is_some() {
                    Inference::OnGuide
                } else {
                    Inference::GuidePoint
                },
            });
        }
        self.prepare_picking();
        let snap = self.infer_snap(pos, None, None, self.doc.snap_to_axes)?;
        Some(if self.snap_to_grid {
            grid::snap_with_geometry(
                snap,
                grid::configured_spacing(&self.doc.camera, &self.doc.display),
                None,
                None,
                &self.doc.model,
                None,
            )
        } else {
            snap
        })
    }

    fn face_anchor_contains(&self, id: u64, point: DVec3) -> bool {
        let model = &self.doc.model;
        let face = &model.faces[&id];
        if model.face_contains(face, point, true) {
            return true;
        }
        // Hole boundaries are also valid edge/vertex anchors, though they are
        // excluded from the filled face's interior hit test.
        let Some(plane) = benchup_core::faces::plane(model, &face.vertices) else {
            return false;
        };
        (point - plane.origin).dot(plane.normal).abs() < 1e-6
            && face.holes.iter().any(|ring| {
                (0..ring.len()).any(|i| {
                    benchup_core::selection::distance_to_segment(
                        plane.project(point),
                        plane.project(model.vertices[&ring[i]].position),
                        plane.project(model.vertices[&ring[(i + 1) % ring.len()]].position),
                    ) < 1e-6
                })
            })
    }

    fn face_anchor_snap(&mut self, pos: Pos2) -> Option<(u64, Snap)> {
        let pixel = dv(pos - self.viewport.min);
        let size = dv(self.viewport.size());
        if self.protected_machining_at(pixel, size) {
            return None;
        }
        self.prepare_picking();
        let ray = self.doc.camera.ray(pixel, size);
        let selected = self.selected_modeling_face();
        let inferred = self.infer_snap(pos, None, None, self.doc.snap_to_axes);
        let hit = selected
            .and_then(|id| {
                self.doc
                    .model
                    .face_hit(&self.doc.model.faces[&id], ray)
                    .map(|(_, point)| (id, point))
            })
            .or_else(|| {
                self.doc
                    .model
                    .nearest_editable_face(ray)
                    .map(|(id, _, point)| (id, point))
            });
        // A nearby edge/vertex can acquire the face even when the raw pointer
        // lies just outside its boundary. Closed groups still need a unique face.
        let (id, point) = hit.or_else(|| {
            let snap = inferred.filter(|snap| snap.kind != Inference::Plane)?;
            let id = selected
                .filter(|id| self.face_anchor_contains(*id, snap.point))
                .or_else(|| {
                    self.doc.model.faces.keys().rev().copied().find(|id| {
                        self.doc.model.parent(*id) == self.doc.model.edit_context
                            && !self.doc.model.is_hidden(*id)
                            && self.face_anchor_contains(*id, snap.point)
                    })
                })?;
            Some((id, snap.point))
        })?;
        if self.design_machining_geometry(id) {
            return None;
        }
        self.snap_on_face(id, point, inferred)
    }

    fn snap_on_face(&self, id: u64, point: DVec3, inferred: Option<Snap>) -> Option<(u64, Snap)> {
        let snap = inferred
            .filter(|snap| {
                snap.kind != Inference::Plane && self.face_anchor_contains(id, snap.point)
            })
            .unwrap_or(Snap {
                point,
                kind: Inference::Plane,
            });
        let snap = if self.snap_to_grid {
            let face = &self.doc.model.faces[&id];
            let plane = benchup_core::faces::plane(&self.doc.model, &face.vertices)?;
            let quantized = grid::snap_with_geometry(
                snap,
                grid::configured_spacing(&self.doc.camera, &self.doc.display),
                Some(plane.normal),
                grid::movement_axis(snap.point, None, None, self.doc.snap_to_axes),
                &self.doc.model,
                None,
            );
            if self.face_anchor_contains(id, quantized.point) {
                quantized
            } else {
                snap
            }
        } else {
            snap
        };
        Some((id, snap))
    }

    fn begin_modeling(&mut self, pos: Pos2, ctx: &egui::Context) {
        self.begin_modeling_with_anchor(pos, ctx, None);
    }

    fn begin_moving_selection(&mut self, ctx: &egui::Context) {
        self.set_tool(Tool::Move);
        let Some(anchor) = self.doc.model.selection_center(&self.selected) else {
            return;
        };
        let pos = self
            .doc
            .camera
            .project(anchor, dv(self.viewport.size()))
            .map_or(self.viewport.center(), |point| {
                self.viewport.min + pv(point)
            });
        self.begin_modeling_with_anchor(pos, ctx, Some(anchor));
        ctx.request_repaint();
    }

    fn begin_modeling_with_anchor(
        &mut self,
        pos: Pos2,
        ctx: &egui::Context,
        anchor: Option<DVec3>,
    ) {
        self.last_move_copy = None;
        let size = dv(self.viewport.size());
        let pixel = dv(pos - self.viewport.min);
        let ray = self.doc.camera.ray(pixel, size);
        if self.tool == Tool::Paint {
            if self.paint_target == PaintTarget::Material {
                self.paint_stock_material(ray, ctx.input(|input| input.modifiers.shift), ctx);
                return;
            }
            if self.paint_target == PaintTarget::Face && self.protected_machining_at(pixel, size) {
                return;
            }
            if let Some((face, _, _)) = self.doc.model.nearest_context_face(ray) {
                if self.paint_target == PaintTarget::Face && self.design_machining_geometry(face) {
                    return;
                }
                let before = self.doc.model.clone();
                let (result, label) = match self.paint_target {
                    PaintTarget::Face => (
                        self.doc.model.paint_face(face, self.paint_color),
                        tr!("app.paint_face"),
                    ),
                    PaintTarget::Group => {
                        let target = self.doc.model.entity_in_context(face).unwrap();
                        (
                            self.doc.model.paint_object(target, self.paint_color),
                            tr!("app.paint_group"),
                        )
                    }
                    PaintTarget::Material => unreachable!(),
                };
                match result {
                    Ok(()) => self.finish_edit(label, before, ctx),
                    Err(message) => self.say(ctx, message),
                }
            } else {
                self.say(ctx, self.paint_instructions());
            }
            return;
        }
        let mut face_id = None;
        let mut offset = None;
        let grip = (self.tool == Tool::Scale)
            .then(|| self.scale_grip_at(pos, ctx))
            .flatten();
        let (anchor, direction) = if matches!(self.tool, Tool::PushPull | Tool::Offset) {
            let selected_face = self.selected_modeling_face();
            let Some((id, snap)) = self.face_anchor_snap(pos) else {
                self.say(ctx, tr!("app.click_a_filled_face_first"));
                return;
            };
            if self.doc.model.is_locked(id) {
                self.say(ctx, tr!("app.unlock_the_face_before_editing_it"));
                return;
            }
            face_id = Some(id);
            let point = snap.point;
            let face = &self.doc.model.faces[&id];
            let plane = benchup_core::faces::plane(&self.doc.model, &face.vertices).unwrap();
            let direction = if self.tool == Tool::PushPull {
                plane.normal
                    * if plane.normal.dot(self.doc.camera.eye() - point) >= 0. {
                        1.
                    } else {
                        -1.
                    }
            } else {
                let Some(mut plan) = offset_tool::Offset::new(&self.doc.model, id) else {
                    self.say(ctx, tr!("core.modeling.cannot_offset_this_corner"));
                    return;
                };
                let (direction, _) = plan.update(point);
                offset = Some(plan);
                direction
            };
            if selected_face != Some(id) {
                self.selected = BTreeSet::from([id]);
            }
            (point, direction)
        } else {
            if anchor.is_none() && self.protected_machining_at(pixel, size) {
                return;
            }
            if self.selected.is_empty() {
                if let Some(id) = self.pick_at(pixel, size, true) {
                    self.selected.insert(id);
                    if self.tool == Tool::Scale {
                        // The first click chooses the target. Its handles are
                        // available on the next click to choose origin/axes.
                        self.snap = None;
                        self.hover = None;
                        self.refresh_scale_cage(ctx);
                        ctx.request_repaint();
                        return;
                    }
                }
            }
            if self.selected.is_empty() {
                self.say(ctx, tr!("app.select_or_click_an_edge_or_face_first"));
                return;
            }
            if self.doc.model.selection_locked(&self.selected) {
                self.say(ctx, tr!("app.unlock_the_selection_before_editing_it"));
                return;
            }
            let Some(anchor) = anchor
                .or_else(|| grip.map(|grip| grip.point))
                .or_else(|| self.selection_anchor_snap(pos).map(|snap| snap.point))
            else {
                return;
            };
            (anchor, DVec3::ZERO)
        };
        let center = grip.map(|grip| grip.origin).unwrap_or_else(|| {
            self.doc
                .model
                .selection_center(&self.selected)
                .unwrap_or(anchor)
        });
        let snap_excluded = self.modeling_snap_exclusions(face_id);
        if self.tool == Tool::Scale {
            self.refresh_scale_cage(ctx);
        }
        let rotation = (self.tool == Tool::Rotate).then(|| self.rotation_at(anchor, ray));
        self.modeling = Some(Modeling {
            base: self.doc.model.clone(),
            entities: self.selected.clone(),
            face: face_id,
            anchor,
            offset,
            pixel: pos,
            pointer: pos,
            center,
            scale_constraint: self
                .axis_constraint()
                .or(grip.and_then(|grip| grip.constraint)),
            scale_grip: grip,
            scale_bounds: (self.tool == Tool::Scale)
                .then(|| self.scale_cage.bounds())
                .flatten(),
            scale_preview: (self.tool == Tool::Scale)
                .then(|| {
                    benchup_core::modeling::ScalePreview::new(&self.doc.model, &self.selected).ok()
                })
                .flatten(),
            preview_scale: None,
            scale_input: None,
            gpu_scale: None,
            rotation,
            direction: if self.tool == Tool::PushPull {
                self.pull_direction(direction)
            } else {
                direction
            },
            unlocked_direction: direction,
            pull_depth: face_id
                .filter(|_| self.tool == Tool::PushPull)
                .map_or(0., |face| {
                    Self::push_pull_depth(&self.doc.model, face, anchor, direction)
                }),
            guides: vec![],
            value: if self.tool == Tool::Scale { 1. } else { 0. },
            copy: self.tool == Tool::Move && self.move_copy,
            keep_starting_face: self.tool == Tool::PushPull && self.push_pull_new_faces,
            preview: None,
            move_snap: matches!(self.tool, Tool::Move | Tool::Rotate | Tool::Scale).then(|| {
                let cache = if self.tool == Tool::Rotate {
                    benchup_core::inference::MoveSnapCache::new(&self.doc.model)
                } else {
                    benchup_core::inference::MoveSnapCache::excluding(
                        &self.doc.model,
                        &snap_excluded,
                    )
                    .with_x_ray(self.tool == Tool::Move)
                };
                cache.with_measurement_visibility(self.doc.display.dimensions)
            }),
            snap_excluded,
            move_preview: (self.tool == Tool::Move)
                .then(|| {
                    benchup_core::modeling::MovePreview::new(&self.doc.model, &self.selected).ok()
                })
                .flatten(),
            copy_preview: None,
            preview_delta: None,
            snap: None,
            error: None,
        });
        self.length_input.clear();
    }

    fn modeling_snap_exclusions(&self, face: Option<u64>) -> BTreeSet<u64> {
        let model = &self.doc.model;
        let selected = face.map(|id| BTreeSet::from([id]));
        let vertices = model.selection_vertices(selected.as_ref().unwrap_or(&self.selected));
        let mut excluded: BTreeSet<_> = model
            .edges
            .values()
            .filter(|edge| {
                if face.is_some() && self.tool != Tool::PushPull {
                    vertices.contains(&edge.a) && vertices.contains(&edge.b)
                } else {
                    vertices.contains(&edge.a) || vertices.contains(&edge.b)
                }
            })
            .map(|edge| edge.id)
            .collect();
        if let Some(face) = face {
            excluded.insert(face);
        }
        if face.is_none() || self.tool == Tool::PushPull {
            // Connected surfaces also change when any of their vertices move.
            excluded.extend(
                model
                    .faces
                    .values()
                    .filter(|face| {
                        face.vertices
                            .iter()
                            .chain(face.holes.iter().flatten())
                            .any(|id| vertices.contains(id))
                    })
                    .map(|face| face.id),
            );
        }
        if face.is_none() {
            excluded.extend(
                model
                    .guides
                    .keys()
                    .copied()
                    .filter(|id| self.entity_cache.selected(model, *id, &self.selected)),
            );
        }
        excluded
    }

    fn offset_snap(&mut self, pos: Pos2) -> Option<Snap> {
        self.prepare_picking();
        let edit = self.modeling.as_ref()?;
        let face = &edit.base.faces[&edit.face?];
        let plane = benchup_core::faces::plane(&edit.base, &face.vertices)?;
        let constraint = self.axis_constraint();
        let snap = self
            .infer_snap(pos, Some(edit.anchor), self.lock, self.doc.snap_to_axes)
            // Free Offset follows its face, including tilted and vertical faces.
            // Explicit locks use the shared axis/plane through the anchor.
            .filter(|snap| {
                if constraint.is_some() {
                    return true;
                }
                if snap.kind == Inference::Plane {
                    return false;
                }
                // A background or adjacent surface must not change the depth
                // of a free pointer target. Soft axis hints must also stay on
                // the edited plane; exact visible references remain available.
                if matches!(
                    snap.kind,
                    Inference::OnFace | Inference::Axis(_) | Inference::OnAxis(_)
                ) && (snap.point - plane.origin).dot(plane.normal).abs() > 1e-6
                {
                    return false;
                }
                let size = dv(self.viewport.size());
                let Some(pixel) = self.doc.camera.project(snap.point, size) else {
                    return false;
                };
                let ray = self.doc.camera.ray(pixel, size);
                // The original face is excluded as a snap target, but it still
                // hides geometry behind it during an inward offset.
                self.face_cache
                    .get(edit.face.unwrap())
                    .hit(ray)
                    .is_none_or(|(t, _)| snap.point.distance(ray.origin) <= t + 1e-5)
            })
            .or_else(|| {
                if constraint.is_some() {
                    return None;
                }
                let ray = self
                    .doc
                    .camera
                    .ray(dv(pos - self.viewport.min), dv(self.viewport.size()));
                let denominator = ray.direction.dot(plane.normal);
                if denominator.abs() < 1e-8 {
                    return None;
                }
                let t = (edit.anchor - ray.origin).dot(plane.normal) / denominator;
                (0.0..1e7).contains(&t).then_some(Snap {
                    point: ray.origin + ray.direction * t,
                    kind: Inference::Plane,
                })
            })?;
        Some(if self.snap_to_grid {
            grid::snap_with_geometry(
                snap,
                grid::configured_spacing(&self.doc.camera, &self.doc.display),
                match constraint {
                    Some(AxisConstraint::Plane(normal)) => Some(normal.vector()),
                    Some(AxisConstraint::Axis(_)) => None,
                    None => Some(plane.normal),
                },
                grid::movement_axis(
                    snap.point,
                    Some(edit.anchor),
                    constraint,
                    self.doc.snap_to_axes,
                ),
                &edit.base,
                Some(&edit.snap_excluded),
            )
        } else {
            snap
        })
    }

    fn push_pull_pointer_value(edit: &Modeling, camera: &Camera, viewport: Rect, pos: Pos2) -> f64 {
        // Snapping can move the anchor off the click ray. Measure from that
        // ray so acquiring a starting point never introduces an extrusion.
        let size = dv(viewport.size());
        let ray = camera.ray(dv(pos - viewport.min), size);
        let start_ray = camera.ray(dv(edit.pixel - viewport.min), size);
        ray.axis(edit.anchor, edit.direction)
            .zip(start_ray.axis(edit.anchor, edit.direction))
            .map(|(p, start)| (p - start).dot(edit.direction))
            .unwrap_or((edit.pixel.y - pos.y) as f64 * camera.distance / size.y)
    }

    fn update_modeling(&mut self, pos: Pos2) {
        if self.tool == Tool::Rotate {
            self.update_rotation(pos);
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _profile = viewport_benchmark::scope("modeling_preview");
        // Recompute when a lock is set, switched, or cleared during a pull.
        let constraint = self.axis_constraint().or_else(|| {
            self.modeling
                .as_ref()
                .filter(|_| self.tool == Tool::Scale)
                .and_then(|edit| edit.scale_grip.and_then(|grip| grip.constraint))
        });
        if self.tool == Tool::Scale {
            let input = scale_tool::Input::capture(self, pos, constraint);
            if let Some(edit) = self.modeling.as_mut() {
                if edit.scale_input.as_ref() == Some(&input) {
                    return;
                }
                edit.scale_input = Some(input);
            }
        }
        let pull_direction = self
            .modeling
            .as_ref()
            .map(|edit| self.pull_direction(edit.unlocked_direction));
        if self.tool == Tool::PushPull
            && let Some(edit) = self.modeling.as_mut()
        {
            edit.direction = pull_direction.unwrap();
        }
        // References may be anywhere under the cursor, including geometry
        // outside the current group. Project them onto the extrusion direction.
        let pull_snap = if self.tool == Tool::PushPull
            && self.modeling.is_some()
            && self.length_input.trim().is_empty()
            && (self.doc.snap_to_geometry || self.doc.snap_to_axes)
        {
            self.prepare_picking();
            self.infer_snap(pos, None, None, self.doc.snap_to_axes).filter(|snap| {
                let edit = self.modeling.as_ref().unwrap();
                matches!(snap.kind, Inference::Origin | Inference::Endpoint
                    | Inference::Midpoint | Inference::FaceCenter | Inference::OnEdge | Inference::OnFace
                    | Inference::OnAxis(_) | Inference::Axis(_))
                    // The unchanged starting surface must not swallow free
                    // movement while the preview moves away from it.
                    && (snap.kind != Inference::OnFace
                        || (snap.point - edit.anchor).dot(edit.direction).abs() > 1e-7)
            })
        } else {
            None
        };
        let pull_snap = pull_snap.map(|snap| {
            if self.snap_to_grid {
                grid::snap_with_geometry(
                    snap,
                    grid::configured_spacing(&self.doc.camera, &self.doc.display),
                    None,
                    None,
                    &self.doc.model,
                    self.modeling.as_ref().map(|edit| &edit.snap_excluded),
                )
            } else {
                snap
            }
        });
        // A reference is only a snap target if the resulting extrusion is
        // valid. Reuse its preview below rather than applying the edit twice.
        let (pull_snap, pull_preview) = pull_snap.map_or((None, None), |snap| {
            let edit = self.modeling.as_ref().unwrap();
            let value = (snap.point - edit.anchor).dot(edit.direction);
            if value.abs() < 1e-7 {
                return (Some(snap), None);
            }
            match Self::modeling_result(Tool::PushPull, edit, value) {
                Ok(model) => (Some(snap), Some(model)),
                Err(_) => (None, None),
            }
        });
        let offset_snap = (self.tool == Tool::Offset && self.length_input.trim().is_empty())
            .then(|| self.offset_snap(pos))
            .flatten();
        let targets = self.snap_targets();
        let guide_snap = self
            .modeling
            .as_ref()
            .filter(|_| matches!(self.tool, Tool::Move | Tool::Scale))
            .and_then(|edit| self.construction_snap(pos, Some(edit.anchor), constraint));
        let Some(edit) = self.modeling.as_mut() else {
            return;
        };
        edit.pointer = pos;
        let size = dv(self.viewport.size());
        edit.value = match self.tool {
            Tool::PushPull => {
                edit.snap = pull_snap;
                pull_snap
                    .map(|snap| (snap.point - edit.anchor).dot(edit.direction))
                    .unwrap_or_else(|| {
                        Self::push_pull_pointer_value(edit, &self.doc.camera, self.viewport, pos)
                    })
            }
            Tool::Offset => {
                edit.snap = offset_snap;
                offset_snap.map_or(edit.value, |snap| {
                    let (direction, value) = edit.offset.as_mut().unwrap().update(snap.point);
                    edit.direction = direction;
                    value
                })
            }
            Tool::Move | Tool::Scale => {
                edit.scale_constraint = constraint;
                edit.guides.clear();
                edit.snap = None;
                if let Some(mut inference) = edit.move_snap.as_mut().unwrap().infer_with_constraint(
                    &self.doc.camera,
                    size,
                    dv(pos - self.viewport.min),
                    edit.anchor,
                    constraint,
                    self.doc.snap_to_geometry,
                    self.doc.snap_to_axes,
                    targets,
                ) {
                    if let Some(guide) = guide_snap.filter(|_| {
                        !matches!(
                            inference.snap.kind,
                            Inference::Endpoint
                                | Inference::Midpoint
                                | Inference::FaceCenter
                                | Inference::Origin
                                | Inference::OnEdge
                        )
                    }) {
                        inference.snap = guide;
                        inference.guides.clear();
                    }
                    let snap = if self.tool == Tool::Scale {
                        Self::scale_snap(
                            edit,
                            inference.snap,
                            self.snap_to_grid.then(|| {
                                grid::configured_spacing(&self.doc.camera, &self.doc.display)
                            }),
                            self.doc.snap_to_axes,
                        )
                    } else if self.snap_to_grid {
                        grid::snap_with_geometry(
                            inference.snap,
                            grid::configured_spacing(&self.doc.camera, &self.doc.display),
                            match constraint {
                                Some(AxisConstraint::Plane(normal)) => Some(normal.vector()),
                                _ => None,
                            },
                            grid::movement_axis(
                                inference.snap.point,
                                Some(edit.anchor),
                                constraint,
                                self.doc.snap_to_axes,
                            ),
                            &edit.base,
                            Some(&edit.snap_excluded),
                        )
                    } else {
                        inference.snap
                    };
                    edit.direction = snap.point - edit.anchor;
                    edit.guides = inference.guides;
                    edit.snap = Some(snap);
                } else if let Some(constraint) = constraint {
                    edit.direction = constraint.project(edit.direction);
                }
                if self.tool == Tool::Scale {
                    // Crossing the center changes the reference's sign, not its size.
                    Self::scale_value(edit, &self.doc.camera, size, self.snap_to_grid).abs()
                } else {
                    edit.direction.length()
                }
            }
            _ => return,
        };
        // Reference targets already combine geometry, axes and grid above.
        // Free extrusion uses grid distances along the normal or locked axis.
        if self.tool == Tool::PushPull
            && self.snap_to_grid
            && pull_snap.is_none()
            && self.length_input.trim().is_empty()
        {
            let spacing = grid::configured_spacing(&self.doc.camera, &self.doc.display);
            edit.value = (edit.value / spacing).round() * spacing;
        }
        let value = precision::modeling_value_with_units(
            self.tool,
            &self.length_input,
            self.doc.display.units,
        )
        .unwrap_or(edit.value);
        if matches!(self.tool, Tool::PushPull | Tool::Offset)
            && value.abs() < 1e-7
            && self.length_input.trim().is_empty()
        {
            edit.preview = None;
            edit.error = None;
            return;
        }
        if self.tool == Tool::Move {
            if edit.copy && edit.copy_preview.is_none() {
                edit.copy_preview = Some(Self::plan_move_copy(&edit.base, &edit.entities));
            }
            let delta = if value.abs() < 1e-7 {
                Some(DVec3::ZERO)
            } else {
                edit.direction
                    .try_normalize()
                    .map(|direction| direction * value)
            };
            let plan = if edit.copy {
                edit.copy_preview
                    .as_ref()
                    .and_then(Option::as_ref)
                    .map(|(base, plan)| (base, plan))
            } else {
                edit.move_preview.as_ref().map(|plan| (&edit.base, plan))
            };
            if let (Some((base, plan)), Some(delta)) = (plan, delta) {
                if edit.preview_delta == Some(delta) {
                    return;
                }
                let mut preview = edit.preview.take().unwrap_or_else(|| base.clone());
                match plan.update(&mut preview, delta) {
                    Ok(()) => {
                        edit.preview = Some(preview);
                        edit.error = None;
                    }
                    Err(error) => {
                        edit.error = Some(error);
                    }
                }
                edit.preview_delta = Some(delta);
                return;
            }
        }
        if self.tool == Tool::Scale {
            let parameters = (edit.center, value, edit.scale_constraint);
            let display = display_scene::effective_display(&self.doc.display, &edit.base, Appearance::original(false));
            let gpu_factors = edit
                .scale_preview
                .as_ref()
                .filter(|_| {
                    self.gpu_ready
                        && renderer::scale_preview_supported(
                            &self.doc.camera,
                            &display,
                            &edit.base,
                            &self.face_cache,
                            self.software_adapter,
                        )
                })
                .and_then(|plan| plan.gpu_factors(edit.center, value, edit.scale_constraint));
            if edit.preview_scale == Some(parameters) && edit.gpu_scale == gpu_factors {
                return;
            }
            edit.gpu_scale = gpu_factors;
            if gpu_factors.is_some() {
                edit.preview = None;
                edit.error = None;
                edit.preview_scale = Some(parameters);
                return;
            }
            if let Some(plan) = &edit.scale_preview {
                let mut preview = edit.preview.take().unwrap_or_else(|| edit.base.clone());
                match plan.update(&mut preview, edit.center, value, edit.scale_constraint) {
                    Ok(()) => {
                        edit.preview = Some(preview);
                        edit.error = None;
                    }
                    Err(error) => {
                        edit.preview = None;
                        edit.error = Some(error);
                    }
                }
                edit.preview_scale = Some(parameters);
                return;
            }
        }
        match pull_preview
            .map(Ok)
            .unwrap_or_else(|| Self::modeling_result(self.tool, edit, value))
        {
            Ok(model) => {
                edit.preview = Some(model);
                edit.error = None;
            }
            Err(error) => {
                edit.preview = None;
                edit.error = Some(error);
            }
        }
        if self.tool == Tool::Scale {
            edit.preview_scale = Some((edit.center, value, edit.scale_constraint));
        }
    }

    fn modeling_preview_snap(&self) -> Option<Snap> {
        let edit = self.modeling.as_ref()?;
        if self.length_input.trim().is_empty()
            && let Some(snap) = edit.snap
        {
            return Some(snap);
        }
        // Typed values move the live marker to the same point as the preview,
        // just as typed drawing lengths move the drawing tool's endpoint.
        let value = precision::modeling_value_with_units(
            self.tool,
            &self.length_input,
            self.doc.display.units,
        )
        .unwrap_or(edit.value);
        let point = match self.tool {
            Tool::Move => edit.anchor + Self::move_delta(edit, value).ok()?,
            Tool::Rotate => Self::rotation_marker(edit, value)?,
            Tool::Scale => {
                let reference = edit.anchor - edit.center;
                let reference = edit
                    .scale_constraint
                    .map_or(reference, |lock| lock.project(reference));
                edit.anchor + reference * (value - 1.)
            }
            Tool::PushPull => edit.anchor + edit.direction * value,
            Tool::Offset => edit.offset.as_ref()?.marker(value),
            _ => return None,
        };
        let kind = edit
            .snap
            .filter(|snap| snap.point.distance(point) < 1e-6)
            .map(|snap| snap.kind)
            .unwrap_or_else(|| {
                self.single_axis_lock()
                    .map_or(Inference::Plane, Inference::Axis)
            });
        Some(Snap { point, kind })
    }

    fn modeling_result(tool: Tool, edit: &Modeling, value: f64) -> Result<Model, &'static str> {
        let mut model = edit.base.clone();
        match tool {
            Tool::PushPull => {
                let face = &model.faces[&edit.face.unwrap()];
                let face_id = face.id;
                let context = model.edit_context;
                model.edit_context = model.parent(face_id);
                if edit.keep_starting_face {
                    model.push_pull_along_with_new_faces(face_id, edit.direction * value)?;
                } else {
                    model.push_pull_along(face_id, edit.direction * value)?;
                }
                model.edit_context = context;
            }
            Tool::Offset => {
                let face = edit.face.unwrap();
                let context = model.edit_context;
                model.edit_context = model.parent(face);
                model.offset_face(face, value)?;
                model.edit_context = context;
            }
            Tool::Rotate => {
                let rotation = edit.rotation.as_ref().unwrap();
                if rotation.reference.is_none() {
                    return Err(tr!("app.click_a_reference_point_away_from_the_pivot"));
                }
                let reference = rotation.reference.unwrap();
                if (reference - rotation.normal * reference.dot(rotation.normal)).length_squared()
                    < 1e-12
                {
                    return Err(tr!("app.the_reference_lies_on_the_rotation_axis_clear"));
                }
                model.rotate_selection(&edit.entities, edit.anchor, rotation.normal, value)?;
            }
            Tool::Scale => model.scale_selection_constrained(
                &edit.entities,
                edit.center,
                value,
                edit.scale_constraint,
            )?,
            Tool::Move => {
                let delta = Self::move_delta(edit, value)?;
                if edit.copy {
                    let source = edit.base.copy_entities(&edit.entities);
                    return Self::move_copies(&edit.base, &source, delta, CopyArray::default())
                        .map(|(model, _)| model);
                }
                model.move_selection(&edit.entities, delta)?;
            }
            _ => return Err(tr!("app.choose_a_modeling_tool")),
        }
        Ok(model)
    }

    fn commit_modeling(&mut self, ctx: &egui::Context) {
        if let Some(pos) = ctx
            .input(|i| i.pointer.hover_pos())
            .filter(|p| self.viewport.contains(*p))
        {
            self.update_modeling(pos);
        }
        if self.tool == Tool::Rotate && self.choose_rotation_reference(ctx) {
            return;
        }
        let Some(edit) = self.modeling.as_ref() else {
            return;
        };
        let value = if self.length_input.trim().is_empty() {
            edit.value
        } else {
            match precision::modeling_value_with_units(
                self.tool,
                &self.length_input,
                self.doc.display.units,
            ) {
                Ok(value) => value,
                Err(message) => {
                    self.say(ctx, message);
                    return;
                }
            }
        };
        match Self::modeling_result(self.tool, edit, value) {
            Ok(model) => {
                let before = edit.base.clone();
                if self.tool == Tool::PushPull {
                    let group = edit
                        .face
                        .and_then(|face| before.entity_in_context(face))
                        .filter(|id| before.objects.contains_key(id));
                    self.selected = group
                        .into_iter()
                        .chain(
                            model
                                .faces
                                .keys()
                                .filter(|id| {
                                    !before.faces.contains_key(id)
                                        && model.parent(**id) == model.edit_context
                                })
                                .next_back()
                                .copied()
                                .or(edit.face.filter(|id| model.faces.contains_key(id)))
                                .filter(|_| group.is_none()),
                        )
                        .collect();
                }
                let copy = (self.tool == Tool::Move && edit.copy).then(|| MoveCopy {
                    base: before.clone(),
                    source: before.copy_entities(&edit.entities),
                    delta: Self::move_delta(edit, value).expect("validated move"),
                });
                if copy.is_some() {
                    self.selected = model
                        .selectable_entities()
                        .into_iter()
                        .filter(|id| !before.contains_entity(id))
                        .collect();
                }
                self.doc.model = model;
                self.modeling = None;
                self.length_input.clear();
                self.finish_edit(
                    if copy.is_some() {
                        tr!("app.move_copy")
                    } else {
                        self.tool.label()
                    },
                    before,
                    ctx,
                );
                self.last_move_copy = copy;
            }
            Err(message) => self.say(ctx, message),
        }
    }

    fn push_pull_modifier(
        &mut self,
        ctx: &egui::Context,
        modifiers: egui::Modifiers,
        shortcuts: bool,
    ) {
        let pressed = modifiers.ctrl && !self.push_pull_modifier_down;
        self.push_pull_modifier_down = modifiers.ctrl;
        if !pressed
            || shortcuts
            || !ctx.input(|i| i.focused)
            || self.tool != Tool::PushPull
            || self.paste_preview.is_some()
        {
            return;
        }
        self.push_pull_new_faces = !self.push_pull_new_faces;
        if let Some(edit) = self.modeling.as_mut() {
            edit.keep_starting_face = self.push_pull_new_faces;
            let pointer = edit.pointer;
            self.update_modeling(pointer);
        }
        ctx.request_repaint();
    }

    fn sidebar_shortcut(&mut self, ctx: &egui::Context) {
        let walking = self.tool == Tool::Walk;
        if self.pending_relation.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Tab)) {
                ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                if let Some(pos) = ctx.input(|i| i.pointer.hover_pos())
                    && self.viewport.contains(pos)
                {
                    self.hover = self.relation_edge_at(pos, true);
                    ctx.request_repaint();
                }
            }
            return;
        }
        // While placing braces on a chain, Tab offers the next slope; it also turns a bevel over.
        if (self.chain_placing.is_some() || self.tool == Tool::Square)
            && ctx.input(|i| i.focused && i.key_pressed(Key::Tab) && !i.modifiers.any())
            && (self.chain_placing.is_some() && self.next_brace_slope() || self.lean_bevel())
        {
            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Tab));
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            ctx.request_repaint();
            return;
        }
        // While sizing a rectangle, Tab switches between its width and height.
        if self.rect_fields_active() {
            let tab = ctx.input_mut(|i| {
                let mut tab = false;
                i.events.retain(|event| {
                    if let egui::Event::Key {
                        key: Key::Tab,
                        pressed: true,
                        modifiers,
                        ..
                    } = event
                        && (!modifiers.any() || *modifiers == egui::Modifiers::SHIFT)
                    {
                        tab = true;
                        false
                    } else {
                        true
                    }
                });
                tab
            });
            if tab {
                self.toggle_rect_field();
                ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                ctx.request_repaint();
            }
            return;
        }
        self.rect_height_active = false;
        self.rect_field_selected = false;
        let consumed = ctx.input_mut(|i| {
            let mut consumed = false;
            if i.focused {
                i.events.retain(|event| {
                    if let egui::Event::Key {
                        key: Key::Tab,
                        pressed: true,
                        repeat,
                        modifiers,
                        ..
                    } = event
                        && (!modifiers.any() || (walking && *modifiers == egui::Modifiers::SHIFT))
                    {
                        consumed = true;
                        if !repeat {
                            self.inspector = !self.inspector;
                        }
                        false
                    } else {
                        true
                    }
                });
            }
            consumed
        });
        if consumed {
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
            ctx.request_repaint();
        }
    }

    fn keyboard(&mut self, ctx: &egui::Context) {
        // Hold-to-orbit and hold-to-pan end whenever text entry, a dialog, or
        // Walk owns the keyboard; they are restored below only when viewport
        // shortcuts apply.
        let orbit_key_was_down = std::mem::take(&mut self.orbit_key_down);
        let pan_key = self.pan_key.take();
        self.pan_key_down = false;
        self.navigation_key_transitions.clear();
        // Track Ctrl through dialogs and shortcut early returns. When modeling
        // input is allowed, replay modifier events from the previous state.
        let pull_modifier_was_down = self.push_pull_modifier_down;
        self.push_pull_modifier_down = ctx.input(|i| i.modifiers.ctrl);
        // Walk owns movement keys, including Space and Shift, before modeling
        // shortcuts can select tools, edit geometry, or open project dialogs.
        if !self.project.start_open
            && self.main_section == MainSection::Design
            && self.tool == Tool::Walk
        {
            self.walk_keyboard(ctx);
            return;
        }
        if ctx.egui_wants_keyboard_input()
            || self.project.blocked()
            || self.screenshot.open
            || self.settings_open
            || self.help
            || self.about
            || self.release_notes.open
            || self.object_creation.is_some()
            || self.knekt_draft.is_some()
            || self.object_rename.is_some()
            || self.text_editor.is_some()
        {
            self.guide_modifier_down =
                ctx.input(|i| i.modifiers.ctrl || i.modifiers.command || i.modifiers.mac_cmd);
            self.guide_toggle_pending = false;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.updates.open {
            return;
        }

        if self.project.blocked() || self.screenshot.open || self.profile_dialog.is_some() {
            return;
        }
        if self.main_section.has_viewport() && self.section_drag.is_some() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.cancel_section_drag(ctx);
            }
            return;
        }
        if self.settings_open {
            return;
        }
        if self.help || self.about || self.release_notes.open {
            let modifiers = ctx.input(|i| i.modifiers);
            self.move_modifier_down = if ctx.os() == egui::os::OperatingSystem::Mac {
                modifiers.alt
            } else {
                modifiers.ctrl
            };
            if (!self.release_notes.open || !egui::Popup::is_any_open(ctx))
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
            {
                self.help = false;
                self.about = false;
                self.release_notes.open = false;
                ctx.memory_mut(|m| {
                    if let Some(id) = m.focused() {
                        m.surrender_focus(id);
                    }
                });
            }
            return;
        }
        if self.main_section != MainSection::Estimate
            && !self.design_exploded()
            && !self.project.start_open
            && self.object_creation.is_none()
            && self.object_rename.is_none()
            && self.text_editor.is_none()
            && ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::COMMAND, Key::F)
                    | i.consume_key(egui::Modifiers::CTRL, Key::F)
            })
        {
            if self.checking_design() {
                ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique("checks/search")));
            } else {
                self.request_outliner_search(ctx);
            }
            return;
        }
        for (modifiers, key, action) in [
            (egui::Modifiers::COMMAND, Key::N, 0),
            (egui::Modifiers::COMMAND, Key::O, 1),
            (egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::S, 2),
            (egui::Modifiers::COMMAND, Key::S, 3),
        ] {
            if ctx.input_mut(|i| i.consume_key(modifiers, key)) {
                match action {
                    0 => self.request_project(projects::Action::New, ctx),
                    1 => self.request_project(projects::Action::Open, ctx),
                    2 => self.save_project(ctx, true),
                    _ => self.save_project(ctx, false),
                }
                return;
            }
        }
        if !self.project.start_open
            && (matches!(self.main_section, MainSection::Plan | MainSection::Drawings | MainSection::Cnc | MainSection::Assembly)
                || self.checking_design())
            && !ctx.egui_wants_keyboard_input()
            && !self.assembly.dialog_open()
        {
            for (modifiers, key, redo) in [
                (
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    Key::Z,
                    true,
                ),
                (egui::Modifiers::COMMAND, Key::Y, true),
                (egui::Modifiers::COMMAND, Key::Z, false),
            ] {
                if ctx.input_mut(|input| input.consume_key(modifiers, key)) {
                    self.undo(ctx, redo);
                    return;
                }
            }
        }
        // Section navigation is available in planning stages too.
        if !self.project.start_open
            && let Some(section) = self.main_section_shortcut(ctx)
        {
            self.switch_main_section(section, ctx);
            return;
        }
        // A viewport can own navigation and docked inspectors even when
        // it does not expose Design's geometry editing tools.
        if self.main_section.has_viewport()
            && !self.project.start_open
            && !ctx.egui_wants_keyboard_input()
            && !ctx.memory(|memory| memory.top_modal_layer().is_some())
            && !egui::Popup::is_any_open(ctx)
            && self.object_creation.is_none()
            && self.object_rename.is_none()
            && self.text_editor.is_none()
            && !self.assembly.dialog_open()
        {
            self.sidebar_shortcut(ctx);
            if self.main_section == MainSection::Assembly {
                self.assembly_shortcuts(ctx);
            }
        }
        if self.project.start_open || !self.main_section.has_modeling_tools() {
            if ctx.input(|input| input.key_pressed(Key::F1)) {
                self.help = true;
            }
            return;
        }
        if self.checking_design() {
            if !ctx.egui_wants_keyboard_input() && !self.checks.report_open
                && !egui::Popup::is_any_open(ctx)
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
            {
                self.exit_check_preview();
            }
            return;
        }
        if self.design_exploded() {
            if ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) {
                return;
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
                self.end_inspection(ctx);
            } else {
                for tool in [Tool::Select, Tool::Orbit] {
                    if let Some(key) = Key::from_name(self.general_settings.tool_shortcut(tool))
                        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key))
                    {
                        self.set_tool(tool);
                        break;
                    }
                }
            }
            return;
        }
        // Let the menu or its child picker handle Escape before cancelling a drawing.
        if ctx.input(|i| i.key_pressed(Key::Escape))
            && (self.viewport_menu_open(ctx) || self.selection_toolbar.menu_open(ctx))
        {
            return;
        }
        if self.component_library_open
            && self.inspector
            && self.object_creation.is_none()
            && self.object_rename.is_none()
            && self.text_editor.is_none()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.component_library_open = false;
            return;
        }
        if self.relationships.is_some() && !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.back_from_relationship(ctx);
            return;
        }
        if selection_toolbar::cancel_dimension_input(ctx) {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.pending_relation.is_some() {
                self.cancel_relation(ctx);
                return;
            }
            if self.tool == Tool::GrainDirection {
                if self.grain_anchor.is_some() {
                    self.stop_drawing();
                    self.hover = None;
                } else {
                    self.set_tool(Tool::Select);
                }
                return;
            }
            if (self.tool == Tool::Router || self.router_editor.active)
                && self.inspector
                && self.object_creation.is_none()
                && self.object_rename.is_none()
                && self.text_editor.is_none()
            {
                self.close_router();
                ctx.request_repaint();
                return;
            }
            if self.cancel_chain_placing() || self.cancel_lath() {
                ctx.request_repaint();
                return;
            }
            let solid_operation = self.solid_first.take().is_some();
            self.flip_hover = None;
            let measurement_operation = self.measurement.take().is_some();
            let editing_operation = self.last_move_copy.is_some()
                || solid_operation
                || measurement_operation
                || self.drawing.is_some()
                || self.modeling.is_some()
                || self.gesture.is_some()
                || self.line_start.is_some()
                || self.paste_preview.is_some()
                || self.object_creation.is_some()
                || self.knekt_draft.is_some()
                || self.object_rename.is_some()
                || self.text_editor.is_some()
                || self.help
                || ctx.egui_wants_keyboard_input();
            if !editing_operation && self.doc.model.edit_context.is_some() {
                self.close_edit_context(ctx);
            }
            self.move_copy = false;
            self.last_move_copy = None;
            let completed_group = self.line_group;
            self.stop_drawing();
            self.modeling = None;
            self.notice = None;
            self.help = false;
            self.paste_preview = None;
            self.object_creation = None;
            self.knekt_draft = None;
            self.object_rename = None;
            self.text_editor = None;
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            self.prompt_drawn_group_name(ctx, completed_group);
        }
        // An empty focused precision field still allows Space to cancel the tool.
        if self.precision_available()
            && !self.dimension_has_typed_value()
            && ctx.memory(|m| m.has_focus(egui::Id::unique("precision_input")))
            && ctx.input(|i| {
                i.modifiers.is_none()
                    && (i.key_pressed(Key::Space)
                        || i.events.iter().any(|event| {
                            matches!(event,
                            egui::Event::Text(text) if text == " ")
                        }))
                    && !i.events.iter().any(|event| {
                        matches!(event,
                        egui::Event::Text(text) if text.chars().any(|c| !c.is_whitespace()))
                    })
            })
        {
            ctx.memory_mut(|m| m.surrender_focus(egui::Id::unique("precision_input")));
            self.set_tool(Tool::Select);
            return;
        }
        if ctx.egui_wants_keyboard_input()
            || self.help
            || self.object_creation.is_some()
            || self.knekt_draft.is_some()
            || self.object_rename.is_some()
            || self.text_editor.is_some()
        {
            let modifiers = ctx.input(|i| i.modifiers);
            self.move_modifier_down = if ctx.os() == egui::os::OperatingSystem::Mac {
                modifiers.alt
            } else {
                modifiers.ctrl
            };
            return;
        }
        self.orbit_key_down = orbit_key_was_down && self.general_settings.hold_v_to_orbit;
        self.pan_key = pan_key.filter(|_| self.general_settings.hold_space_to_pan);
        self.pan_key_down = self.pan_key.is_some();
        // Track text ownership here, but defer navigation and tap actions until
        // the viewport replays the corresponding pointer/key event sequence.
        let mut orbit_key_down = self.orbit_key_down;
        if self.main_section == MainSection::Joinery
            && self.joinery_edit_members().is_some()
            && ctx.input(|i| {
                i.events.iter().any(|e| {
                    matches!(e, egui::Event::Key {
                key: Key::E, pressed: true, repeat: false, modifiers, ..
            } if !modifiers.any())
                })
            })
        {
            self.toggle_joinery_explosion();
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        let copy_event = events.iter().any(|e| matches!(e, egui::Event::Copy));
        let cut_event = events.iter().any(|e| matches!(e, egui::Event::Cut));
        let paste_event = events.iter().any(|e| matches!(e, egui::Event::Paste(_)));
        let shortcuts = events.iter().any(|event| match event {
            egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_) => true,
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                // Web backends emit physical modifier keys as Key events too.
                // Ctrl itself toggles modeling modes, rather than a shortcut.
                (modifiers.ctrl || modifiers.mac_cmd)
                    && !matches!(
                        key,
                        Key::ControlLeft
                            | Key::ControlRight
                            | Key::AltLeft
                            | Key::AltRight
                            | Key::ShiftLeft
                            | Key::ShiftRight
                            | Key::SuperLeft
                            | Key::SuperRight
                    )
            }
            _ => false,
        });
        let space_pressed = events.iter().any(|event| {
            matches!(event, egui::Event::Key { key: Key::Space, pressed: true, .. })
        });
        self.push_pull_modifier_down = pull_modifier_was_down;
        for event in events {
            match event {
                egui::Event::ModifiersChanged(modifiers) => {
                    self.push_pull_modifier(ctx, modifiers, shortcuts);
                    self.move_modifier(ctx, modifiers, shortcuts);
                    self.guide_modifier(ctx, modifiers, shortcuts);
                }
                egui::Event::Copy => self.context_action(ctx, ContextAction::Copy),
                egui::Event::Cut => self.context_action(ctx, ContextAction::Cut),
                egui::Event::Paste(text) => {
                    self.context_position = None;
                    if let Some(json) = text
                        .strip_prefix("benchup-geometry-v1\n")
                        .or_else(|| text.strip_prefix("ketchup-geometry-v1\n"))
                    {
                        match serde_json::from_str::<GeometryClipboard>(json) {
                            Ok(clipboard)
                                if clipboard.anchor.is_finite()
                                    && clipboard.model.validate().is_ok() =>
                            {
                                self.clipboard = Some(clipboard)
                            }
                            _ => {
                                self.say(ctx, tr!("app.the_clipboard_geometry_could_not_be_read"));
                                continue;
                            }
                        }
                    }
                    self.context_action(
                        ctx,
                        if ctx.input(|i| i.modifiers.shift) {
                            ContextAction::PasteInPlace
                        } else {
                            ContextAction::Paste
                        },
                    );
                }
                egui::Event::Key {
                    key: Key::V,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if self.orbit_key_available(modifiers) => {
                    orbit_key_down = true;
                    self.navigation_key_transitions.push(event);
                }
                egui::Event::Key {
                    key: Key::V,
                    pressed: false,
                    ..
                } if orbit_key_down => {
                    orbit_key_down = false;
                    self.navigation_key_transitions.push(event);
                }
                // The held orbit key must not type into a pending dimension.
                egui::Event::Text(text) if orbit_key_down && text.eq_ignore_ascii_case("v") => {}
                egui::Event::Key {
                    key: Key::Space,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if self.pan_key_available(modifiers) => {
                    self.pan_key = Some(PanKey {
                        pressed_at: ctx.input(|i| i.time),
                        used: self.panning(),
                    });
                    self.navigation_key_transitions.push(event);
                }
                egui::Event::Key {
                    key: Key::Space,
                    pressed: false,
                    ..
                } => {
                    if let Some(pan_key) = self.pan_key.take() {
                        self.navigation_key_transitions.push(event);
                        // Decide taps here rather than in the viewport, which
                        // ignores input while a view animates.
                        let held = ctx.input(|i| i.time) - pan_key.pressed_at;
                        if !pan_key.used && held <= SPACE_TAP_SECONDS {
                            self.tap_navigation_key(Key::Space, ctx);
                        }
                    }
                }
                egui::Event::PointerButton { pressed: true, .. } => {
                    if let Some(pan_key) = &mut self.pan_key {
                        pan_key.used = true;
                    }
                }
                // Space's key event decides between a tap and a pan. Its text may
                // come first, and repeats while the key is held.
                egui::Event::Text(text)
                    if text == " "
                        && (space_pressed || self.pan_key.is_some())
                        && !self.dimension_has_typed_value() => {}
                egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } => {
                    let command = modifiers.command || modifiers.ctrl;
                    let pull_input = self.tool == Tool::PushPull
                        && self.modeling.is_some()
                        && modifiers.ctrl
                        && !modifiers.mac_cmd
                        && matches!(
                            key,
                            Key::Enter
                                | Key::Backspace
                                | Key::ArrowRight
                                | Key::ArrowLeft
                                | Key::ArrowUp
                                | Key::ArrowDown
                        );
                    if command && !pull_input {
                        match key {
                            Key::Z => self.undo(ctx, modifiers.shift),
                            Key::Y => self.undo(ctx, true),
                            Key::A => {
                                self.selected = self.doc.model.selectable_entities();
                                self.prune_design_machining_selection(ctx);
                                if !self.doc.display.guides {
                                    self.selected
                                        .retain(|id| !self.doc.model.guides.contains_key(id));
                                }
                            }
                            Key::C if !copy_event => self.context_action(ctx, ContextAction::Copy),
                            Key::X if !cut_event => self.context_action(ctx, ContextAction::Cut),
                            Key::V if !paste_event => {
                                self.context_position = None;
                                self.context_action(
                                    ctx,
                                    if modifiers.shift {
                                        ContextAction::PasteInPlace
                                    } else {
                                        ContextAction::Paste
                                    },
                                );
                            }
                            _ => {}
                        }
                        continue;
                    }
                    // Letter keys belong to an in-progress dimension, including
                    // unit suffixes. Letter shortcuts resume after the dimension is cleared.
                    if self.precision_available()
                        && self.dimension_has_typed_value()
                        && ((Key::A..=Key::Z).contains(&key) || key == Key::Space)
                    {
                        continue;
                    }
                    if self.main_section == MainSection::Shaping && !modifiers.any() {
                        match key {
                            Key::ArrowUp | Key::ArrowDown => {
                                self.step_shaping_feature(key == Key::ArrowDown, ctx);
                                continue;
                            }
                            Key::Delete | Key::Backspace => {
                                self.remove_shaping_feature(ctx);
                                continue;
                            }
                            _ => {}
                        }
                    }
                    if let Some(tool) = self.general_settings.tool_for_key(key) {
                        self.set_tool(tool);
                        continue;
                    }
                    // Tool shortcuts win over the volume toggle, so a conflicting
                    // assignment can never shadow a tool.
                    if self.general_settings.volume.hotkey() == Some(key) {
                        self.toggle_printer_volume(ctx);
                        continue;
                    }
                    match key {
                        Key::Delete if self.pull_lath_pin(ctx) => {}
                        Key::Delete => self.erase_selected(ctx),
                        Key::Backspace => {
                            if self.rect_fields_active() {
                                self.rect_input_backspace();
                            } else if self.precision_available() {
                                self.length_input.pop();
                            } else if !self.pull_lath_pin(ctx) {
                                self.erase_selected(ctx);
                            }
                        }
                        Key::Enter if self.measurement_precision_available() => {
                            self.commit_measurement_value(ctx)
                        }
                        Key::Enter if self.tool == Tool::Line => self.commit_line(ctx, true),
                        Key::Enter if self.drawing.is_some() => self.commit_drawing(ctx),
                        Key::Enter if self.modeling.is_some() => self.commit_modeling(ctx),
                        Key::Enter if self.last_move_copy.is_some() => self.commit_move_array(ctx),
                        Key::ArrowRight | Key::ArrowLeft | Key::ArrowUp
                            if self.tool == Tool::Flip =>
                        {
                            self.apply_flip(
                                match key {
                                    Key::ArrowRight => Axis::X,
                                    Key::ArrowLeft => Axis::Y,
                                    _ => Axis::Z,
                                },
                                ctx,
                            );
                        }
                        Key::ArrowRight | Key::ArrowLeft | Key::ArrowUp if self.can_lock_axes() => {
                            let axis = match key {
                                Key::ArrowRight => Axis::X,
                                Key::ArrowLeft => Axis::Y,
                                _ => Axis::Z,
                            };
                            self.toggle_axis_lock(axis, ctx);
                        }
                        Key::ArrowDown => self.set_axis_lock(None, ctx),
                        Key::F1 => self.help = true,
                        // View keys only act when no dimension can be typed, so + - and letters
                        // always go to a length or formula being entered.
                        Key::Z if !modifiers.alt && !self.precision_available() => {
                            if modifiers.shift {
                                self.fit(ctx);
                            } else {
                                self.fit_selection_or_model(ctx);
                            }
                        }
                        Key::Plus | Key::Equals | Key::Minus
                            if !modifiers.alt && !modifiers.ctrl && !self.precision_available() =>
                        {
                            self.zoom_step(ctx, key != Key::Minus);
                        }
                        _ => {}
                    }
                }
                egui::Event::Text(text) if self.precision_available() => {
                    // Some backends deliver Space as text alone. Do not seed an
                    // empty dimension with it.
                    if text == " " && !self.dimension_has_typed_value() {
                        self.set_tool(Tool::Select);
                        continue;
                    }
                    if text.chars().all(|c| {
                        c.is_ascii_alphanumeric()
                            || matches!(
                                c,
                                '.' | '-'
                                    | '+'
                                    | '*'
                                    | '/'
                                    | '('
                                    | ')'
                                    | ','
                                    | '\''
                                    | '"'
                                    | ' '
                                    | '°'
                            )
                            || c == ':' && matches!(self.tool, Tool::Rotate | Tool::Protractor | Tool::Square | Tool::Compass)
                    }) && self.length_input.len() + text.len() <= precision::MAX_INPUT_LEN
                    {
                        if self.rect_fields_active() {
                            self.rect_input_text(&text);
                        } else {
                            self.length_input.push_str(&text);
                        }
                    }
                }
                _ => {}
            }
        }
        self.push_pull_modifier_down = ctx.input(|i| i.modifiers.ctrl);
        // The release is missing when another window took it.
        if !ctx.input(|i| i.key_down(Key::Space)) {
            self.pan_key = None;
        }
    }

    /// Plain V, or Shift + V for panning, starts hold-to-orbit. Command
    /// modifiers keep Paste, and letters belong to a dimension being typed.
    fn orbit_key_available(&self, modifiers: egui::Modifiers) -> bool {
        self.general_settings.hold_v_to_orbit
            && !(modifiers.ctrl || modifiers.command || modifiers.mac_cmd || modifiers.alt)
            && !(self.precision_available() && !self.length_input.is_empty())
    }

    /// Space pans with the left button from any tool. During another drag it
    /// keeps its own shortcut, and it belongs to a dimension being typed.
    fn pan_key_available(&self, modifiers: egui::Modifiers) -> bool {
        self.general_settings.hold_space_to_pan
            && !(modifiers.ctrl || modifiers.command || modifiers.mac_cmd || modifiers.alt)
            && (self.gesture.is_none() || self.panning())
            && !(self.precision_available() && self.dimension_has_typed_value())
    }

    /// A tapped navigation key keeps its own shortcut, with the same precedence
    /// as ordinary keys: a tool first, then the volume toggle.
    fn tap_navigation_key(&mut self, key: Key, ctx: &egui::Context) {
        if let Some(tool) = self.general_settings.tool_for_key(key) {
            self.set_tool(tool);
        } else if self.general_settings.volume.hotkey() == Some(key) {
            self.toggle_printer_volume(ctx);
        }
    }

    fn icon_button(
        ui: &mut egui::Ui,
        kind: &str,
        label: &str,
        enabled: bool,
        color: Color32,
    ) -> bool {
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(32., 32.),
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
        if enabled && (response.hovered() || response.has_focus()) {
            ui.painter().rect_filled(
                rect,
                5,
                ui.visuals().widgets.hovered.weak_bg_fill,
            );
        }
        if enabled {
            ControlPalette::for_ui(ui).paint_focus(ui, &response, 5);
        }
        icons::line_icon(
            ui.painter(),
            rect.center(),
            kind,
            if enabled {
                color
            } else {
                color.gamma_multiply(0.3)
            },
        );
        response.on_hover_text(label).clicked() && enabled
    }
    /// Quiet icon button in the app bar: muted at rest, ink under the pointer or focus.
    fn app_bar_icon(
        ui: &mut egui::Ui,
        kind: &str,
        label: &str,
        tooltip: &str,
        enabled: bool,
    ) -> egui::Response {
        let response = ui.add_enabled(
            enabled,
            egui::Button::new("")
                .min_size(egui::vec2(32., 32.))
                .corner_radius(8)
                .frame_when_inactive(false),
        );
        let controls = ControlPalette::for_ui(ui);
        let color = if !enabled {
            controls.muted.gamma_multiply(0.4)
        } else if response.hovered() || response.has_focus() {
            controls.ink
        } else {
            controls.muted
        };
        icons::sized_line_icon(
            ui.painter(),
            response.rect.center(),
            kind,
            color,
            APP_BAR_ICON_SIZE,
        );
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
        response.on_hover_text(tooltip)
    }
    /// Window buttons share the quiet style of the app bar. Only Close turns red.
    #[cfg(not(target_arch = "wasm32"))]
    fn window_button(ui: &mut egui::Ui, kind: &str, label: &str) -> bool {
        let (rect, response) = ui.allocate_exact_size(egui::vec2(32., 32.), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        let controls = ControlPalette::for_ui(ui);
        let mut color = controls.muted;
        if response.hovered() || response.has_focus() {
            let (fill, ink) = if kind == "close" {
                (ACCENT, Color32::WHITE)
            } else {
                (ui.visuals().widgets.hovered.weak_bg_fill, controls.ink)
            };
            ui.painter().rect_filled(rect, 8, fill);
            color = ink;
        }
        controls.paint_focus(ui, &response, 8);
        icons::sized_line_icon(ui.painter(), rect.center(), kind, color, APP_BAR_ICON_SIZE);
        response.on_hover_text(label).clicked()
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn window_controls(ui: &mut egui::Ui) {
        // Keep the three buttons together, apart from the rest of the bar.
        let spacing = std::mem::replace(&mut ui.spacing_mut().item_spacing.x, 0.);
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        // The toolbar flows right to left, placing Close at the outer edge.
        if Self::window_button(ui, "close", tr!("common.close")) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let (icon, label) = if maximized {
            ("restore", tr!("app.restore"))
        } else {
            ("maximize", tr!("app.maximize"))
        };
        if Self::window_button(ui, icon, label) {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
        if Self::window_button(ui, "minimize", tr!("app.minimize")) {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        ui.spacing_mut().item_spacing.x = spacing;
        ui.add_space(12.);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn window_resize_handles(ui: &mut egui::Ui) {
        use egui::{CursorIcon, ResizeDirection};

        if ui.input(|i| {
            i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)
        }) {
            return;
        }
        let rect = ui.ctx().viewport_rect();
        // Removing native decorations also removes their resize grips on some platforms.
        // Keep thin edge grips and larger corner targets without taking space from the UI.
        for (x, y, direction, cursor) in [
            (-1, -1, ResizeDirection::NorthWest, CursorIcon::ResizeNwSe),
            (0, -1, ResizeDirection::North, CursorIcon::ResizeVertical),
            (1, -1, ResizeDirection::NorthEast, CursorIcon::ResizeNeSw),
            (-1, 0, ResizeDirection::West, CursorIcon::ResizeHorizontal),
            (1, 0, ResizeDirection::East, CursorIcon::ResizeHorizontal),
            (-1, 1, ResizeDirection::SouthWest, CursorIcon::ResizeNeSw),
            (0, 1, ResizeDirection::South, CursorIcon::ResizeVertical),
            (1, 1, ResizeDirection::SouthEast, CursorIcon::ResizeNwSe),
        ] {
            let thickness = if x != 0 && y != 0 { 12. } else { 4. };
            let range = |min: f32, max: f32, side| match side {
                -1 => (min, min + thickness),
                1 => (max - thickness, max),
                _ => (min + 12., max - 12.),
            };
            let (left, right) = range(rect.left(), rect.right(), x);
            let (top, bottom) = range(rect.top(), rect.bottom(), y);
            let response = ui
                .interact(
                    Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom)),
                    ui.scope_id().with(("window_resize", x, y)),
                    Sense::drag(),
                )
                .on_hover_cursor(cursor);
            if response.drag_started_by(egui::PointerButton::Primary) {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
            }
        }
    }

    fn main_menu(&mut self, ui: &mut egui::Ui, colors: Palette, button_size: Vec2) {
        let ctx = ui.ctx().clone();
        let label = tr!("app.main_menu");
        let logo = egui::Atom::paint(Vec2::splat(28.), |ui, args| {
            icons::logo(ui.painter(), args.rect);
        });
        let response = ui
            .scope(|ui| {
                ui.spacing_mut().button_padding = egui::vec2(5., 4.);
                ui.add(
                    egui::Button::new((logo, icons::dropdown_atom(colors.ink)))
                        .gap(6.)
                        .min_size(button_size)
                        .corner_radius(8)
                        .frame_when_inactive(false)
                        // Dragging from the menu button must not move the window.
                        .sense(Sense::click_and_drag()),
                )
            })
            .inner;
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), label)
        });
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

        let at_start = self.project.start_open;
        app_menu::show_main_menu(&response, |ui| {
            ui.visuals_mut().override_text_color = Some(colors.ink);
            ui.set_min_width(144.);
            app_menu::show_section(ui, tr!("app.file"), |ui| {
                ui.visuals_mut().override_text_color = Some(colors.ink);
                let file_command = |ui: &mut egui::Ui, label, icon, modifiers, key| {
                    let item = Self::menu_item_button(ui, label, Some(icon));
                    ui.add(crate::menu::with_shortcut(&ctx, item, modifiers, key))
                        .menu_activated()
                };
                let command = egui::Modifiers::COMMAND;
                if !at_start && file_command(ui, tr!("app.new_project"), "new", command, Key::N) {
                    self.request_project(projects::Action::New, &ctx);
                    ui.close();
                }
                if file_command(ui, tr!("common.open"), "open", command, Key::O) {
                    self.request_project(projects::Action::Open, &ctx);
                    ui.close();
                }
                #[cfg(not(target_arch = "wasm32"))]
                if !at_start || !self.project.recent.is_empty() {
                    self.recent_projects_menu(ui, &ctx);
                }
                if !at_start {
                    if file_command(ui, tr!("common.save"), "save", command, Key::S) {
                        self.save_project(&ctx, false);
                        ui.close();
                    }
                    if file_command(
                        ui,
                        tr!("app.save_as"),
                        "save",
                        command | egui::Modifiers::SHIFT,
                        Key::S,
                    ) {
                        self.save_project(&ctx, true);
                        ui.close();
                    }
                    if self.account.sharing_available()
                        && ui
                            .add(Self::menu_item_button(
                                ui,
                                self.share_menu_label(),
                                Some("share"),
                            ))
                            .menu_activated()
                    {
                        self.start_sharing(&ctx);
                        ui.close();
                    }
                }
                ui.separator();
                Self::menu_submenu(ui, tr!("app.import"), Some("import"), |ui| {
                    for (extension, label, help) in [
                        (
                            "skp",
                            tr!("app.sketchup_skp"),
                            tr!("app.editable_groups_holes_and_solid_colors_no_textures"),
                        ),
                        (
                            "stl",
                            tr!("app.stl_stl_millimetres"),
                            tr!("app.ascii_or_binary_geometry_only_coordinates_interpreted_as"),
                        ),
                        (
                            "obj",
                            tr!("app.wavefront_obj_obj_metres"),
                            tr!("app.faces_and_lines_including_negative_vertex_indices_metres"),
                        ),
                        (
                            "dxf",
                            tr!("app.dxf_2d_dxf"),
                            tr!("app.text_dxf_line_straight_lwpolyline_arc_and_circle"),
                        ),
                    ] {
                        if ui
                            .add(egui::Button::new(label))
                            .on_hover_text(help)
                            .menu_activated()
                            && !self.project.blocked()
                        {
                            self.project.import_format = extension.into();
                            self.import_model(&ctx);
                            ui.close();
                        }
                    }
                });
                if !at_start {
                    Self::menu_submenu(ui, tr!("app.export"), Some("export"), |ui| {
                        for (stl, label, help) in [
                            (
                                false,
                                tr!("app.wavefront_obj_obj"),
                                tr!("app.visible_edges_and_triangulated_faces_in_metres_z"),
                            ),
                            (
                                true,
                                tr!("app.stl_stl_millimetres"),
                                tr!("app.binary_stl_of_visible_faces_in_millimetres_z"),
                            ),
                        ] {
                            if ui
                                .add(egui::Button::new(label))
                                .on_hover_text(help)
                                .menu_activated()
                                && !self.project.blocked()
                            {
                                self.project.export_stl = stl;
                                self.export_model(&ctx);
                                ui.close();
                            }
                        }
                        if self.main_section == MainSection::Assembly {
                            self.hardware_export_menu_item(ui);
                        }
                    });
                }
                ui.separator();
                if ui
                    .add(Self::menu_item_button(
                        ui,
                        tr!("app.settings"),
                        Some("settings"),
                    ))
                    .menu_activated()
                {
                    self.settings_open = true;
                    ui.close();
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    ui.separator();
                    if ui
                        .add(Self::menu_item_button(ui, tr!("app.quit"), None))
                        .menu_activated()
                    {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        ui.close();
                    }
                }
            });
            if !at_start && self.main_section.has_modeling_tools() {
                self.design_menu_sections(ui, colors, &ctx);
            }
            app_menu::show_section(ui, tr!("app.help"), |ui| {
                const BENCHUP_WEBSITE_URL: &str = "https://zerobuck3d.github.io/benchup/";

                ui.visuals_mut().override_text_color = Some(colors.ink);
                if ui
                    .add(crate::menu::with_shortcut(
                        &ctx,
                        Self::menu_item_button(
                            ui,
                            tr!("app.keyboard_shortcuts"),
                            Some("settings_shortcuts"),
                        ),
                        egui::Modifiers::NONE,
                        Key::F1,
                    ))
                    .menu_activated()
                {
                    self.help = true;
                    ui.close();
                }
                ui.separator();
                if ui
                    .add(Self::menu_item_button(
                        ui,
                        tr!("app.report_a_bug"),
                        None,
                    ))
                    .menu_activated()
                {
                    crate::system_info::request_issue(&ctx);
                    ui.close();
                }
                if ui
                    .add(Self::menu_item_button(ui, tr!("app.benchup_website"), None))
                    .menu_activated()
                {
                    ctx.open_url(egui::OpenUrl::new_tab(BENCHUP_WEBSITE_URL));
                    ui.close();
                }
                if ui
                    .add(Self::menu_item_button(ui, tr!("app.github"), None))
                    .menu_activated()
                {
                    ctx.open_url(egui::OpenUrl::new_tab(
                        "https://github.com/zerobuck3d/benchup",
                    ));
                    ui.close();
                }
                ui.separator();
                if ui
                    .add(Self::menu_item_button(
                        ui,
                        tr!("app.download_desktop_app"),
                        Some("import"),
                    ))
                    .menu_activated()
                {
                    ctx.open_url(egui::OpenUrl::new_tab(BENCHUP_WEBSITE_URL));
                    ui.close();
                }
                if ui
                    .add(Self::menu_item_button(
                        ui,
                        tr!("app.release_notes"),
                        Some("history"),
                    ))
                    .menu_activated()
                {
                    self.release_notes.open();
                    ui.close();
                }
                #[cfg(not(target_arch = "wasm32"))]
                if ui
                    .add(Self::menu_item_button(
                        ui,
                        tr!("app.check_for_updates"),
                        Some("import"),
                    ))
                    .menu_activated()
                {
                    self.updates.open = true;
                    self.updates.check(&ctx, false);
                    ui.close();
                }
                ui.separator();
                if ui
                    .add(Self::menu_item_button(
                        ui,
                        tr!("app.system_information"),
                        Some("diagnostics"),
                    ))
                    .menu_activated()
                {
                    crate::system_info::open(&ctx);
                    ui.close();
                }
                if ui
                    .add(Self::menu_item_button(
                        ui,
                        tr!("app.about_benchup"),
                        Some("info"),
                    ))
                    .menu_activated()
                {
                    self.about = true;
                    ui.close();
                }
            });
        });
    }

    fn design_menu_sections(&mut self, ui: &mut egui::Ui, colors: Palette, ctx: &egui::Context) {
        app_menu::show_section(ui, tr!("app.edit"), |ui| {
            if self.design_exploded() {
                ui.disable();
            }
            ui.visuals_mut().override_text_color = Some(colors.ink);
            Self::configure_entity_menu(ui);
            if self.main_section == MainSection::Design
                && ui.add(Self::menu_item_button(ui, tr!("checks.check").to_owned(), Some("checks"))).menu_activated()
            {
                self.open_design_checks();
                ui.close();
            }
            for (redo, action, label, modifiers) in [
                (
                    false,
                    tr!("common.undo"),
                    self.history_action_label(false),
                    egui::Modifiers::COMMAND,
                ),
                (
                    true,
                    tr!("common.redo"),
                    self.history_action_label(true),
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                ),
            ] {
                let enabled = label.is_some();
                let label = label
                    .map(|label| tr!("app.history_menu_action", action = action, label = label))
                    .unwrap_or_else(|| action.to_owned());
                let item =
                    Self::menu_item_button(ui, label, Some(if redo { "redo" } else { "undo" }));
                if ui
                    .add_enabled(
                        enabled,
                        crate::menu::with_shortcut(ctx, item, modifiers, Key::Z),
                    )
                    .menu_activated()
                {
                    self.undo(ctx, redo);
                    ui.close();
                }
            }
            ui.separator();
            self.context_position = None;
            self.entity_menu(ui, |_, _| {});
            ui.separator();
            if ui
                .add_enabled(
                    !self.doc.model.guides.is_empty() && !self.project.blocked(),
                    Self::menu_item_button(ui, tr!("app.delete_guides"), None),
                )
                .menu_activated()
            {
                self.delete_construction_guides(ctx);
                ui.close();
            }
        });
        app_menu::show_section(ui, tr!("app.view"), |ui| {
            ui.visuals_mut().override_text_color = Some(colors.ink);
            self.view_menu(ui);
        });
        app_menu::show_section(ui, tr!("app.tools"), |ui| {
            ui.visuals_mut().override_text_color = Some(colors.ink);
            if ui
                .add_enabled(
                    !self.project.blocked(),
                    Self::menu_item_button(ui, tr!("app.screenshot"), Some("screenshot")),
                )
                .menu_activated()
            {
                self.screenshot.open = true;
                ui.close();
            }
        });
    }

    fn project_heading(&mut self, ui: &mut egui::Ui, colors: Palette, foreground: Color32) {
        const MAX_WIDTH: f32 = 174.;
        const MENU_BUTTON_SIZE: Vec2 = egui::vec2(56., 38.);
        const LINE_SPACING: f32 = 1.;

        let text_width = ((ui.available_width() * 0.225).min(MAX_WIDTH)
            - MENU_BUTTON_SIZE.x
            - ui.spacing().item_spacing.x)
            .max(0.)
            * 1.33;
        self.main_menu(ui, colors, MENU_BUTTON_SIZE);

        if self.project.start_open {
            ui.label(
                RichText::new(tr!("start.brand"))
                    .size(text_size::SUBTITLE)
                    .semibold()
                    .color(foreground),
            );
            return;
        }
        let autosave = self.general_settings.autosave;
        let unsaved = if autosave {
            self.save_error.is_some()
        } else {
            self.project.modified
        };
        let status = if unsaved {
            tr!("app.unsaved")
        } else if !autosave {
            tr!("app.autosave_off")
        } else if self.dirty_since.is_some() || storage::is_pending() {
            tr!("app.saving")
        } else if self.storage_recovery {
            tr!("app.new_workspace")
        } else if self.project.modified {
            tr!("app.modified_saved_locally")
        } else {
            tr!("app.saved_locally")
        };
        let dark = ui.visuals().dark_mode;
        let status_color = match (dark, unsaved) {
            (true, true) => Color32::from_rgb(243, 177, 145),
            (_, true) => colors.accent,
            (_, false) => colors.muted,
        };
        let status_help = if !autosave {
            tr!("settings.autosave_off_hint")
        } else {
            self.save_error.as_deref().unwrap_or_else(|| {
                if self.project.modified {
                    tr!("app.autosaved_on_this_device_use_file_save_to")
                } else {
                    tr!("app.your_model_stays_on_this_device")
                }
            })
        };
        let title_font = semibold(text_size::SUBTITLE);
        let status_font = FontId::proportional(text_size::SECONDARY);
        let text_height = ui.fonts_mut(|fonts| {
            fonts.row_height(&title_font) + LINE_SPACING + fonts.row_height(&status_font)
        });
        ui.allocate_ui_with_layout(
            egui::vec2(text_width, text_height),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(text_width);
                ui.spacing_mut().item_spacing.y = LINE_SPACING;
                ui.add(
                    crate::natural_text::Label::new(
                        RichText::new(&self.doc.name)
                            .font(title_font)
                            .color(foreground),
                    )
                    .truncate(),
                );
                ui.add(
                    crate::natural_text::Label::new(
                        RichText::new(status).font(status_font).color(status_color),
                    )
                    .truncate(),
                )
                .on_hover_text(status_help);
            },
        );
    }

    fn paint_section_badge(
        painter: &egui::Painter,
        center: Pos2,
        number: usize,
        selected: bool,
        colors: Palette,
        dark: bool,
    ) {
        let (fill, border, text) = if selected && dark {
            (colors.accent, Stroke::NONE, colors.canvas)
        } else if selected {
            (Color32::from_rgb(207, 54, 44), Stroke::NONE, Color32::WHITE)
        } else {
            (colors.surface, Stroke::new(1., colors.border), colors.muted)
        };
        painter.circle(center, MainSection::BADGE_SIZE / 2., fill, border);
        painter.text(
            center,
            Align2::CENTER_CENTER,
            number,
            FontId::proportional(text_size::SMALL),
            text,
        );
    }

    fn main_section_groups(&mut self, ui: &mut egui::Ui, gap: Rect, colors: Palette) {
        // Tabs are as tall as the other buttons of the app bar.
        const GROUP_HEIGHT: f32 = 38.;
        const GROUP_PADDING: f32 = 3.;
        const GROUP_GAP: f32 = 16.;
        const TAB_GAP: f32 = 2.;
        const COMPACT_BUTTON_WIDTH: f32 = 26.;
        // Numbered badges sit closer to the edge than icons, so both look centered.
        const LEADING_PADDING: [f32; 2] = [8., 12.];
        const TRAILING_PADDING: f32 = 14.;
        const LABEL_GAP: f32 = 8.;

        let painter = ui.painter().clone();
        let dark = ui.visuals().dark_mode;
        let controls = ControlPalette::for_ui(ui);
        let mut groups = [
            MainSection::NUMBERED.as_slice(),
            MainSection::PLANNING.as_slice(),
        ]
        .map(|entries| {
            entries
                .iter()
                .map(|&button| {
                    let label = painter.layout_no_wrap(
                        button.label().into(),
                        crate::theme::medium(text_size::BODY),
                        Color32::PLACEHOLDER,
                    );
                    (button, label)
                })
                .collect::<Vec<_>>()
        });
        let gaps = |count: usize| TAB_GAP * count.saturating_sub(1) as f32;
        let compact_width =
            |count: usize| GROUP_PADDING * 2. + COMPACT_BUTTON_WIDTH * count as f32 + gaps(count);
        if compact_width(groups[0].len()) + GROUP_GAP + compact_width(groups[1].len()) > gap.width()
        {
            groups[1].clear();
            if compact_width(groups[0].len()) > gap.width() {
                groups[0].truncate(1);
            }
        }
        if compact_width(groups[0].len()) > gap.width() {
            return;
        }

        let group_gap = if groups[1].is_empty() { 0. } else { GROUP_GAP };
        let symbol_sizes = [MainSection::BADGE_SIZE, 14.];
        // Whole-point widths keep the animated indicator aligned when it
        // returns to a tab after a change of direction.
        let ideal = |group: usize, text: f32| {
            LEADING_PADDING[group] + symbol_sizes[group] + LABEL_GAP + text.ceil() + TRAILING_PADDING
        };
        let group_width = |index: usize| {
            let entries = &groups[index];
            if entries.is_empty() {
                return 0.;
            }
            2. * GROUP_PADDING + gaps(entries.len())
                + entries.iter().map(|(_, label)| ideal(index, label.size().x)).sum::<f32>()
        };
        // Reduce padding before switching the report group to icons.
        let full = [group_width(0), group_width(1)];
        let count = groups.iter().map(Vec::len).sum::<usize>() as f32;
        let excess = ((full[0] + full[1] + group_gap - gap.width()) / count).ceil();
        let trim = if (1.0..=12.0).contains(&excess) { excess } else { 0. };
        let leading = LEADING_PADDING.map(|padding| padding - (trim / 3.).floor());
        let label_gap = LABEL_GAP - (trim / 6.).floor();
        let labeled_width = |group: usize, text: f32| ideal(group, text) - trim;
        let mut widths = groups.each_ref().map(|entries| {
            if entries.is_empty() {
                0.
            } else {
                compact_width(entries.len())
            }
        });
        let mut show_labels = [false; 2];
        // Spend the available width on workspace names first, then report names.
        for (index, entries) in groups.iter().enumerate() {
            let full_width = full[index] - trim * entries.len() as f32;
            if !entries.is_empty() && full_width + group_gap + widths[1 - index] <= gap.width() {
                widths[index] = full_width;
                show_labels[index] = true;
            }
        }
        // Keep the active workspace legible when only its label fits.
        let active = self.main_section;
        let active_group = usize::from(active.icon().is_some());
        let active_label_extra = groups[active_group]
            .iter()
            .find(|(button, _)| *button == active)
            .map_or(0., |(_, label)| {
                labeled_width(active_group, label.size().x) - COMPACT_BUTTON_WIDTH
            });
        let compact_total = widths.iter().sum::<f32>() + group_gap;
        let show_active_label =
            !show_labels[active_group] && compact_total + active_label_extra <= gap.width();
        if show_active_label {
            widths[active_group] += active_label_extra;
        }
        let total_width = widths.iter().sum::<f32>() + group_gap;
        let mut left = gap.center().x - total_width / 2.;
        let rule = Stroke::new(1., colors.border);
        // The bar is recessed and the open stage is the one surface that rises from it.
        let (well, tab) = if dark {
            (colors.paper, controls.subtle)
        } else {
            (controls.subtle, controls.surface)
        };
        let mut buttons = Vec::with_capacity(groups.iter().map(Vec::len).sum());
        for (index, entries) in groups.into_iter().enumerate() {
            if entries.is_empty() {
                continue;
            }
            let numbered = index == 0;
            let group = Rect::from_min_size(
                egui::pos2(left, gap.center().y - GROUP_HEIGHT / 2.),
                egui::vec2(widths[index], GROUP_HEIGHT),
            );
            painter.rect(group, 11, well, rule, egui::StrokeKind::Inside);
            // Presses between buttons must not start a native title-bar drag.
            ui.interact(
                group,
                ui.make_persistent_id(("main_section_group", numbered)),
                Sense::CLICK | Sense::DRAG,
            );

            let mut x = left + GROUP_PADDING;
            for (position, (button, label)) in entries.into_iter().enumerate() {
                let selected = button == active;
                let show_label = show_labels[index] || (selected && show_active_label);
                let width = if show_label {
                    labeled_width(index, label.size().x)
                } else {
                    COMPACT_BUTTON_WIDTH
                };
                let rect = Rect::from_min_size(
                    egui::pos2(x, group.top() + GROUP_PADDING),
                    egui::vec2(width, GROUP_HEIGHT - 2. * GROUP_PADDING),
                );
                x = rect.right() + TAB_GAP;
                let button_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                let response = button_ui.interact(
                    rect,
                    ui.make_persistent_id(("main_section", button)),
                    Sense::click_and_drag(),
                );
                if response.clicked() {
                    self.switch_main_section(button, ui.ctx());
                }
                buttons.push((button, label, position, show_label, index, response));
            }
            left = group.right() + group_gap;
        }

        for (button, _, _, _, _, response) in &buttons {
            if *button != self.main_section && response.hovered() {
                painter.rect_filled(response.rect, 8, controls.hover);
            }
        }
        if let Some((_, _, _, _, _, response)) =
            buttons.iter().find(|entry| entry.0 == self.main_section)
        {
            // Track each edge relative to the bar so a window move or resize keeps it centered.
            let origin = gap.center();
            let id = ui.make_persistent_id("main_section_indicator");
            let duration = ui.style().animation_time.min(0.14);
            let edge = |index, value| {
                ui.ctx()
                    .animate_value_with_time(id.with(index), value, duration)
            };
            let target = response.rect;
            let indicator = Rect::from_min_max(
                egui::pos2(
                    origin.x + edge(0, target.left() - origin.x),
                    origin.y + edge(1, target.top() - origin.y),
                ),
                egui::pos2(
                    origin.x + edge(2, target.right() - origin.x),
                    origin.y + edge(3, target.bottom() - origin.y),
                ),
            );
            let painter = painter.with_clip_rect(gap);
            let shadow = egui::Shadow {
                offset: [0, 1],
                blur: 3,
                spread: 0,
                color: Color32::from_black_alpha(if dark { 100 } else { 28 }),
            };
            painter.add(shadow.as_shape(indicator, 8));
            painter.rect(indicator, 8, tab, rule, egui::StrokeKind::Inside);
        }
        for (button, label, position, show_label, group, response) in buttons {
            let symbol = symbol_sizes[group];
            let rect = response.rect;
            let selected = button == self.main_section;
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::Button,
                    response.enabled(),
                    selected,
                    button.label(),
                )
            });
            controls.paint_focus(ui, &response, 8);
            let center = if show_label {
                egui::pos2(
                    rect.left() + leading[group] + symbol / 2.,
                    rect.center().y,
                )
            } else {
                rect.center()
            };
            // These icons and labels use the parent painter, outside button_ui.
            let foreground = if selected || response.hovered() {
                controls.ink
            } else {
                controls.muted
            };
            if let Some(icon) = button.icon() {
                icons::sized_line_icon(&painter, center, icon, foreground, 26.);
            } else {
                Self::paint_section_badge(&painter, center, position + 1, selected, colors, dark);
            }
            if show_label {
                let pos = egui::pos2(
                    center.x + symbol / 2. + label_gap,
                    center.y - label.size().y / 2.,
                );
                painter.galley(pos, label, foreground);
            } else {
                response.on_hover_text(button.label());
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn fullscreen_button(ui: &mut egui::Ui) {
        let Some(document) = web_sys::window().and_then(|window| window.document()) else {
            return;
        };
        let fullscreen = document.fullscreen_element().is_some();
        let (icon, label) = if fullscreen {
            ("exit_fullscreen", tr!("app.exit_fullscreen"))
        } else {
            ("fullscreen", tr!("app.enter_fullscreen"))
        };
        let enabled = fullscreen || document.fullscreen_enabled();
        if Self::app_bar_icon(ui, icon, label, label, enabled).clicked() {
            let transition = toggle_fullscreen();
            let ctx = ui.ctx().clone();
            wasm_bindgen_futures::spawn_local(async move {
                let _ = wasm_bindgen_futures::JsFuture::from(transition).await;
                ctx.request_repaint();
            });
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let colors = Palette::for_ui(ui);
        let dark = ui.visuals().dark_mode;
        let foreground = colors.ink;
        let ctx = ui.ctx().clone();
        egui::Panel::top("top_bar")
            .exact_size(APP_BAR_HEIGHT)
            .frame(
                egui::Frame::new()
                    .fill(Surfaces::for_ui(ui).header)
                    .inner_margin(APP_BAR_MARGIN),
            )
            .show(ui, |ui| {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    // Register the background first so buttons and text fields own their input.
                    let title_bar = ui.interact(
                        ui.max_rect() + APP_BAR_MARGIN,
                        ui.scope_id().with("window_drag"),
                        Sense::click_and_drag(),
                    );
                    if title_bar.double_clicked() {
                        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                    } else if title_bar.drag_started_by(egui::PointerButton::Primary) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                }
                ui.visuals_mut().override_text_color = Some(foreground);
                let compact_app_bar = ui.max_rect().width() < 900.;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    #[cfg(not(target_arch = "wasm32"))]
                    Self::window_controls(ui);
                    #[cfg(not(target_arch = "wasm32"))]
                    if self.updates.ready() && ui.button(tr!("app.update_ready")).clicked() {
                        self.updates.open = true;
                    }
                    if self.account.sharing_available() {
                        let avatar = ui
                            .add(
                                egui::Button::new("")
                                    .min_size(egui::vec2(32., 32.))
                                    .corner_radius(16)
                                    .stroke(Stroke::new(1., foreground.gamma_multiply(0.65))),
                            )
                            .on_hover_text(
                                self.account
                                    .user
                                    .as_ref()
                                    .map_or(tr!("app.account_not_connected"), |user| {
                                        user.name.as_str()
                                    }),
                            );
                        avatar.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("app.account"))
                        });
                        if let Some(texture) = &self.account.texture {
                            egui::Image::new((texture.id(), avatar.rect.size()))
                                .corner_radius(16)
                                .paint_at(ui, avatar.rect.shrink(1.));
                        } else if let Some(user) = &self.account.user {
                            let initial = user
                                .name
                                .chars()
                                .next()
                                .unwrap_or('?')
                                .to_uppercase()
                                .to_string();
                            ui.painter().text(
                                avatar.rect.center(),
                                Align2::CENTER_CENTER,
                                initial,
                                FontId::proportional(text_size::VALUE),
                                foreground,
                            );
                        } else {
                            icons::line_icon(
                                ui.painter(),
                                avatar.rect.center(),
                                "account",
                                foreground,
                            );
                        }
                        if self.account.user.is_some() {
                            self.account.avatar_menu(&avatar);
                        } else if avatar.clicked() {
                            self.account.open = true;
                        }
                        ui.add(egui::Separator::default().vertical().spacing(12.));
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    if self.project.start_open {
                        let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                        let (icon, label) = if fullscreen {
                            ("exit_fullscreen", tr!("app.exit_fullscreen"))
                        } else {
                            ("fullscreen", tr!("app.enter_fullscreen"))
                        };
                        if Self::app_bar_icon(ui, icon, label, label, true).clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
                        }
                    }
                    #[cfg(target_arch = "wasm32")]
                    Self::fullscreen_button(ui);
                    let label = tr!("app.suggest_a_feature");
                    let tooltip = tr!("app.suggest_a_feature_on_github");
                    let suggestion = if compact_app_bar {
                        Self::app_bar_icon(ui, "suggest_feature", label, tooltip, true)
                    } else {
                        let icon = egui::Atom::paint(egui::vec2(16., 16.), |ui, args| {
                            icons::sized_line_icon(
                                ui.painter(),
                                args.rect.center(),
                                "suggest_feature",
                                args.fallback_text_color,
                                APP_BAR_ICON_SIZE,
                            );
                        });
                        ui.scope(|ui| {
                            ui.spacing_mut().button_padding.x = 12.;
                            ui.spacing_mut().icon_spacing = 6.;
                            ui.add(
                                egui::Button::new((icon, label))
                                    .min_size(egui::vec2(0., 32.))
                                    .corner_radius(8),
                            )
                        })
                        .inner
                        .on_hover_text(tooltip)
                    };
                    suggestion.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::Button, suggestion.enabled(), label)
                    });
                    if suggestion.clicked() {
                        crate::system_info::request_issue(&ctx);
                    }
                    let (icon, label) = if dark {
                        ("sun", tr!("app.switch_to_light_mode"))
                    } else {
                        ("moon", tr!("app.switch_to_dark_mode"))
                    };
                    if Self::app_bar_icon(ui, icon, label, label, true).clicked() {
                        self.pending_theme = Some(if dark {
                            egui::Theme::Light
                        } else {
                            egui::Theme::Dark
                        });
                        ctx.request_repaint();
                    }
                    self.agent_status_chip(ui);
                    let mut section_gap = ui.available_rect_before_wrap();
                    let section_padding = ui.spacing().item_spacing.x;
                    let left_end = ui
                        .with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            if compact_app_bar {
                                let spacing = ui.spacing_mut();
                                spacing.item_spacing.x = 4.;
                                spacing.button_padding.x = 5.;
                            }
                            self.project_heading(ui, colors, foreground);
                            if self.project.start_open {
                                return ui.min_rect().right();
                            }
                            ui.add_space(8.);
                            ui.scope(|ui| {
                                for (redo, kind, action, label) in [
                                    (
                                        false,
                                        "undo",
                                        tr!("common.undo"),
                                        self.history_action_label(false),
                                    ),
                                    (
                                        true,
                                        "redo",
                                        tr!("common.redo"),
                                        self.history_action_label(true),
                                    ),
                                ] {
                                    let enabled = label.is_some() && !self.design_exploded();
                                    let tooltip = label
                                        .map(|label| {
                                            tr!(
                                                "app.history_menu_action",
                                                action = action,
                                                label = label
                                            )
                                        })
                                        .unwrap_or_else(|| action.to_owned());
                                    if Self::app_bar_icon(ui, kind, &tooltip, &tooltip, enabled)
                                        .clicked()
                                    {
                                        self.undo(&ctx, redo);
                                    }
                                }
                            });
                            ui.min_rect().right()
                        })
                        .inner;
                    section_gap.min.x = left_end + section_padding;
                    if !self.project.start_open {
                        self.main_section_groups(ui, section_gap, colors);
                    }
                });
            });
    }
    fn tool_hint(&self, ctx: &egui::Context) -> std::borrow::Cow<'static, str> {
        if self.main_section == MainSection::Assembly {
            return self.assembly.hint(&self.doc.model);
        }
        let modifiers = ctx.input(|i| i.modifiers);
        let orbit_key = self.orbit_key_down && !self.drawing_orbit_modifier(modifiers);
        let drawing_orbit = self.drawing_orbit_modifier(modifiers);
        let navigating = self
            .gesture
            .as_ref()
            .is_some_and(|g| matches!(g.kind, GestureKind::Navigate { .. }));
        if let Some(status) = self.shared_status(ctx.input(|i| i.time)) {
            return status.into();
        }
        let message = if self.pan_key_down || self.panning() {
            tr!("app.hold_space_pan_status")
        } else if orbit_key {
            tr!("app.hold_v_orbit_status")
        } else if drawing_orbit {
            tr!("app.move_the_cursor_to_orbit_hold_shift_to")
        } else if navigating {
            let shift = ctx.input(|i| i.modifiers.shift);
            let button = self.gesture.as_ref().map(|gesture| gesture.button);
            match (self.general_settings.navigation_pans(button, shift), shift) {
                (true, true) => tr!("app.panning_release_shift_to_orbit"),
                (true, false) => tr!("app.panning_hold_shift_to_orbit"),
                (false, true) => tr!("app.orbiting_release_shift_to_pan"),
                (false, false) => tr!("app.orbiting_hold_shift_to_pan"),
            }
        } else if self.paste_preview.is_some() {
            if self.tool == Tool::Move {
                tr!("sidebar.click_to_place_the_component_escape_to_cancel")
            } else {
                tr!("app.click_to_place_the_copy_escape_to_cancel")
            }
        } else if self.tool == Tool::PushPull && self.push_pull_new_faces {
            tr!("app.push_pull_new_faces_status")
        } else if self.drilling() {
            self.router.grid.hint()
        } else if self.shaping_is_duplicating() {
            tr!("shaping.place_duplicate")
        } else if self.shaping_brush_profile().is_some() {
            tr!("shaping.apply_profile")
        } else if self.main_section == MainSection::Shaping && self.tool == Tool::Select {
            tr!("shaping.select_hint")
        } else if self.tool == Tool::Rotate {
            self.rotation_status()
        } else if self.tool == Tool::Move {
            if self.last_move_copy.is_some() {
                tr!("app.copy_placed_type_3_to_divide_the_span")
            } else if self.modeling.is_some() && !self.move_copy {
                return tr!("app.click_to_confirm_esc_to_cancel", self.tool.label()).into();
            } else {
                match (ctx.os() == egui::os::OperatingSystem::Mac, self.move_copy) {
                    (true, true) => tr!("app.copy_option_toggles_move_click_to_place_type"),
                    (true, false) => tr!("app.move_option_toggles_copy_click_base_point_and"),
                    (false, true) => tr!("app.copy_ctrl_toggles_move_click_to_place_type"),
                    (false, false) => tr!("app.move_ctrl_toggles_copy_click_base_point_and"),
                }
            }
        } else if self.tool.is_solid() {
            self.solid_status()
        } else if self.tool.is_measuring() {
            self.measurement_status()
        } else if self.tool == Tool::Walk {
            self.walk_status()
        } else if let Some(hint) = self.material_tool_hint() {
            return hint;
        } else if self.tool == Tool::Paint {
            self.paint_instructions()
        } else if self.grain_anchor.is_some() {
            tr!("grain_direction.click_to_confirm")
        } else if self.tool == Tool::Line && self.line_start.is_some() {
            tr!("app.click_to_finish_type_length_enter_esc_to")
        } else if self.sketch_thickness_input_available() {
            tr!("sketch.adjust_thickness_status")
        } else if self.sketch_thickness().is_some() {
            tr!("sketch.thickness_status")
        } else if self.drawing.is_some() && self.tool.is_rectangle() {
            tr!("app.click_the_opposite_corner_type_width_height_5m")
        } else if self.drawing.is_some() && matches!(self.tool, Tool::Circle | Tool::Polygon) {
            tr!("app.click_to_set_the_radius_type_a_radius")
        } else if self.drawing.is_some() && self.tool == Tool::Freehand {
            tr!("app.release_to_finish_type_total_length_enter_esc")
        } else if let Some(drawing) = self.drawing.as_ref().filter(|_| self.tool == Tool::Arc) {
            if drawing.arc_end.is_some() {
                tr!("app.arc_choose_through_point")
            } else {
                tr!("app.arc_choose_end")
            }
        } else if self.tool == Tool::Select {
            // One line over the model. The tooltip of the tool has the full text.
            tr!("tools.select_hint")
        } else {
            self.tool.instructions()
        };
        message.into()
    }
    fn toolbar_precision(&mut self, ui: &mut egui::Ui) {
        if self.tool == Tool::Text
            || (self.doc.display.dimension_input_overlay && !self.tool.is_measuring())
        {
            return;
        }
        let colors = Palette::for_ui(ui);
        if self.tool.is_measuring() && !self.measurement_precision_available() {
            if let Some(value) = self.measurement_value() {
                ui.text_label(RichText::new(value).monospace().semibold());
                let label = if self.tool == Tool::Protractor {
                    tr!("app.angle")
                } else {
                    tr!("app.distance")
                };
                ui.text_label(
                    RichText::new(label)
                        .size(text_size::SECONDARY)
                        .color(colors.muted),
                );
            }
            return;
        }
        if !self.precision_available() {
            return;
        }

        let rectangular = self.tool.is_rectangle();
        let hint = if self.measurement_precision_available() {
            self.measurement_value().unwrap_or_default()
        } else if let Some(edit) = &self.modeling {
            match self.tool {
                Tool::Scale => format!("{:.3}", edit.value),
                Tool::Rotate => self.doc.display.units.format_angle(edit.value),
                _ => self.doc.display.units.format_length(edit.value),
            }
        } else if self.last_move_copy.is_some() {
            "/3 or 3x".into()
        } else if let (Some(choice), Some(stock)) = (self.sketch_thickness(), self.sketch_stock()) {
            let depth = self.sketch_depth(choice, stock).unwrap_or_default();
            self.doc.display.units.format_length(depth)
        } else if self.drawing.is_some() && rectangular {
            "5m,50mm".into()
        } else if self.drawing.is_some() {
            "5cm".into()
        } else if let (Some(a), Some(b)) = (self.line_start, self.snap) {
            self.doc.display.units.format_length(a.distance(b.point))
        } else {
            self.doc.display.units.format_length(0.)
        };
        let width = (ui.available_width() * 0.5).min(if rectangular { 300. } else { 212. });
        let tooltip = if matches!(self.tool, Tool::Rotate | Tool::Protractor) {
            tr!(
                "app.enter_an_angle_or_formula_such_as_90",
                self.doc.display.units.angle.label()
            )
        } else {
            tr!(
                "app.use_lengths_or_formulas_60cm_89mm_1m_20cm",
                self.doc.display.units.length.label()
            )
        };
        let field = ui
            .add(
                egui::TextEdit::singleline(&mut self.length_input)
                    .id(egui::Id::unique("precision_input"))
                    .desired_width(width)
                    .font(egui::TextStyle::Monospace)
                    .hint_text(hint)
                    .char_limit(precision::MAX_INPUT_LEN)
                    .margin(egui::vec2(9., 6.)),
            )
            .on_hover_text(tooltip);
        let ctx = ui.ctx();
        if (field.has_focus() || field.lost_focus()) && ctx.input(|i| i.key_pressed(Key::Enter)) {
            if self.measurement_precision_available() {
                self.commit_measurement_value(ctx);
            } else if self.modeling.is_some() {
                self.commit_modeling(ctx);
            } else if self.last_move_copy.is_some() {
                self.commit_move_array(ctx);
            } else if self.drawing.is_some() {
                self.commit_drawing(ctx);
            } else {
                self.commit_line(ctx, true);
            }
            field.surrender_focus();
        }
        if let Some(readout) = self.dimension_note() {
            ui.text_label(RichText::new(readout).monospace());
        }
        ui.text_label(
            RichText::new(self.precision_field_label())
                .size(text_size::SECONDARY)
                .color(colors.muted),
        );
    }
    fn snap_marker(&self, p: &egui::Painter, point: Pos2, paper: Color32, snap: Snap, lock: Option<Axis>) -> Color32 {
        let color = match snap.kind {
            Inference::Axis(a) | Inference::OnAxis(a) => self.axis_color(a),
            Inference::Midpoint => Color32::from_rgb(
                self.doc.display.midpoint_color[0],
                self.doc.display.midpoint_color[1],
                self.doc.display.midpoint_color[2],
            ),
            _ => self.inference_color(),
        };
        let color = lock.map(|axis| self.axis_color(axis)).unwrap_or(color);
        match snap.kind {
            Inference::Midpoint => {
                p.add(egui::Shape::convex_polygon(
                    vec![
                        point + egui::vec2(0., -5.),
                        point + egui::vec2(-5., 4.),
                        point + egui::vec2(5., 4.),
                    ],
                    paper,
                    Stroke::new(1.5, color),
                ));
            }
            Inference::Endpoint | Inference::Origin => {
                p.rect_filled(
                    Rect::from_center_size(point, egui::vec2(7., 7.)),
                    1,
                    paper,
                );
                p.rect_stroke(
                    Rect::from_center_size(point, egui::vec2(7., 7.)),
                    1,
                    Stroke::new(1.5, color),
                    egui::StrokeKind::Inside,
                );
            }
            _ => {
                p.circle_stroke(point, 4., Stroke::new(1.5, color));
            }
        }
        color
    }

    fn snap_badge(p: &egui::Painter, at: Pos2, paper: Color32, color: Color32, label: &str) {
        let galley =
            p.layout_no_wrap(label.into(), FontId::proportional(text_size::SMALL), color);
        p.rect_filled(
            Rect::from_min_size(
                at - egui::vec2(6., 4.),
                galley.size() + egui::vec2(12., 8.),
            ),
            4,
            paper.gamma_multiply(0.95),
        );
        p.galley(at, galley, color);
    }

    fn viewport_tool_label(&self, tool: Tool) -> &'static str {
        if self.main_section == MainSection::Assembly && tool == Tool::Select {
            tr!("assembly.interact")
        } else if self.main_section == MainSection::Assembly && tool == Tool::Move {
            tr!("assembly.position")
        } else {
            tool.label()
        }
    }
    fn tool_tooltip(&self, response: egui::Response, tool: Tool) -> egui::Response {
        if !self.doc.display.tool_tooltips {
            return response;
        }
        response.on_hover_ui(|ui| {
            let shortcut = shortcut_input::key_label(self.general_settings.tool_shortcut(tool));
            let title = if shortcut.is_empty() {
                self.viewport_tool_label(tool).to_owned()
            } else {
                tr!(
                    "app.tool_with_shortcut",
                    tool = self.viewport_tool_label(tool),
                    shortcut = shortcut
                )
            };
            ui.text_strong(title);
            let instructions = if self.main_section == MainSection::Assembly && tool == Tool::Select {
                tr!("assembly.interact_hint")
            } else if self.main_section == MainSection::Assembly && tool == Tool::Move {
                tr!("assembly.position_hint")
            } else {
                tool.instructions()
            };
            ui.text_label(crate::key_hint::plain(ui.ctx(), instructions));
            if self.main_section == MainSection::Shaping
                && matches!(
                    tool,
                    Tool::Arc | Tool::Circle | Tool::Freehand | Tool::PushPull
                )
            {
                ui.text_weak(tr!("shaping.cut_outline"));
            }
        })
    }
    fn tool_menu_item(&mut self, ui: &mut egui::Ui, tool: Tool, active: bool) -> egui::Response {
        let colors = ControlPalette::for_ui(ui);
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), crate::menu::ITEM_HEIGHT),
            Sense::click_and_drag(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, true, active, tool.label())
        });
        if active || response.contains_pointer() || response.has_focus() {
            ui.painter()
                .rect_filled(
                    rect,
                    crate::menu::ITEM_RADIUS,
                    if active { colors.subtle } else { colors.hover },
                );
        }
        colors.paint_focus(ui, &response, crate::menu::ITEM_RADIUS);
        let color = if active || response.hovered() {
            colors.ink
        } else {
            colors.muted
        };
        icons::rail_tool(
            ui.painter(),
            Rect::from_center_size(
                egui::pos2(rect.left() + 18., rect.center().y),
                egui::vec2(20., 20.),
            ),
            tool,
            color,
        );
        let shortcut = self.general_settings.tool_shortcut(tool);
        let label = ui.painter().layout_no_wrap(
            tool.label().to_owned(),
            FontId::proportional(text_size::BODY),
            color,
        );
        let label_rect = Align2::LEFT_CENTER
            .anchor_size(egui::pos2(rect.left() + 38., rect.center().y), label.size());
        ui.painter().galley(label_rect.min, label, color);
        ui.painter().text(
            egui::pos2(rect.right() - 8., rect.center().y),
            Align2::RIGHT_CENTER,
            shortcut_input::key_label(shortcut),
            FontId::proportional(text_size::SMALL),
            colors.muted,
        );
        self.tool_tooltip(response, tool)
    }
    fn paint_instructions(&self) -> &'static str {
        match self.paint_target {
            PaintTarget::Face => tr!("app.click_a_face_to_apply_this_color"),
            PaintTarget::Group => tr!("app.click_a_face_in_a_group_or_component"),
            PaintTarget::Material => {
                if self.active_material_brush().is_some() {
                    tr!("design.brush_instructions")
                } else {
                    tr!("design.choose_brush")
                }
            }
        }
    }

    fn selected_part_id(&self) -> Option<u64> {
        self.selected
            .first()
            .copied()
            .filter(|id| self.selected.len() == 1 && self.doc.model.objects.contains_key(id))
    }

    fn sidebar_selection_heading(&mut self, ui: &mut egui::Ui, part: Option<u64>) {
        let colors = crate::theme::ControlPalette::for_ui(ui);
        let secondary = crate::theme::PartsTextColors::for_ui(ui);
        let title_font = semibold(text_size::TITLE);
        egui::Frame::NONE
            .inner_margin(egui::Margin {
                left: sidebar::INSPECTOR_MARGIN + 6,
                right: sidebar::INSPECTOR_MARGIN + 6,
                top: 14,
                bottom: 4,
            })
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.;
                ui.spacing_mut().interact_size.y = 18.;
                let title_height = ui.fonts_mut(|fonts| fonts.row_height(&title_font));
                let group_height = ui
                    .fonts_mut(|fonts| fonts.row_height(&FontId::proportional(text_size::SMALL)))
                    .max(ui.spacing().interact_size.y)
                    + 6.;
                ui.set_min_height(title_height + ui.spacing().item_spacing.y + group_height);
                let Some(id) = part else {
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), ui.min_size().y),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.text_label(
                                RichText::new(tr!("app.nothing_selected"))
                                    .font(title_font)
                                    .color(secondary.muted),
                            );
                        },
                    );
                    return;
                };
                let revision = self.document_revision(ui.ctx());
                let model = &self.doc.model;
                let size = self.outliner_cache.part_size(model, revision, id);
                let count = self
                    .outliner_cache
                    .identical_part_count(model, revision, id);
                let object = &model.objects[&id];
                let name = if object.name.trim().is_empty() {
                    tr!("outliner.entity_number", id = id)
                } else {
                    object.name.clone()
                };
                ui.add(
                    crate::natural_text::Label::new(RichText::new(name).font(title_font))
                        .truncate(),
                );
                ui.horizontal_wrapped(|ui| {
                    egui::Frame::new()
                        .fill(colors.subtle)
                        .corner_radius(9)
                        .inner_margin(egui::Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(sidebar::part_shape_label(model, object, size))
                                    .size(text_size::SMALL)
                                    .color(secondary.muted),
                            );
                        });
                    if count > 1 {
                        ui.text_label(
                            RichText::new(tr!("design.identical_parts", count = count))
                                .size(text_size::BODY)
                                .color(secondary.muted),
                        );
                    }
                });
                if model.selection_locked(&self.selected) {
                    ui.text_label(RichText::new(tr!("app.locked")).color(self.axis_color(Axis::Z)));
                }
            });
        ui.add(egui::Separator::default().spacing(2.));
    }

    fn selected_part_edit_allowed(&self, ctx: &egui::Context) -> bool {
        self.shared_edit_allowed(ctx)
            && !self.doc.model.selection_protected(&self.selected)
            && self.history_preview.is_none()
    }

    fn entity_info_contents(&mut self, ui: &mut egui::Ui) {
        if self.image_properties(ui) {
            return;
        }
        let revision = self.document_revision(ui.ctx());
        let object_id = self.selected_part_id();
        let part_size =
            object_id.and_then(|id| self.outliner_cache.part_size(&self.doc.model, revision, id));
        let writable = object_id.is_some_and(|id| {
            self.selected_part_edit_allowed(ui.ctx()) && !self.doc.model.is_hidden(id)
        });
        let mut resize = None;
        if let Some(size) = part_size {
            use crate::inspector_table::{Column, InspectorTable};
            let lengths = size.lengths();
            let labels = [
                tr!("stock_settings.length"),
                tr!("stock_settings.width"),
                tr!("stock_settings.thickness"),
            ];
            let units = self.doc.display.units;
            let unit = units.length.symbol();
            let secondary = crate::theme::PartsTextColors::for_ui(ui);
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), 16.),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.text_label(section_label(ui, tr!("cutting_view.size")));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.text_label(
                            RichText::new(unit)
                                .size(text_size::SMALL)
                                .color(secondary.muted),
                        );
                    });
                },
            );
            let mut table = InspectorTable::new(ui.available_width(), [Column::flex(1.); 3]);
            table.row(ui, "part_size", |column, ui| {
                let formatted = units.format_length(lengths[column]);
                let display = formatted
                    .strip_suffix(unit)
                    .unwrap_or(&formatted)
                    .trim_end();
                let id = ui.make_persistent_id(("part_size_input", object_id, revision, column));
                let colors = crate::theme::ControlPalette::for_ui(ui);
                let state = ui
                    .read_response(id)
                    .map(|r| r.widget_state())
                    .unwrap_or_default();
                let value = egui::Frame::new()
                    .fill(colors.surface)
                    .stroke(colors.outline(state))
                    .corner_radius(8)
                    .inner_margin(egui::Margin::symmetric(9, 6))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        ui.spacing_mut().interact_size.y = 0.;
                        ui.set_min_height(35.);
                        ui.add(
                            egui::Label::new(
                                RichText::new(labels[column])
                                    .size(text_size::SMALL)
                                    .color(secondary.muted),
                            )
                            .truncate(),
                        )
                        .on_hover_text(labels[column]);
                        selection_toolbar::dimension_field(
                            ui,
                            id,
                            display,
                            writable && lengths[column] > 1e-7,
                            |ui, edit| {
                                ui.add(
                                    edit.frame(egui::Frame::NONE)
                                        .margin(egui::Margin::ZERO)
                                        .font(semibold(text_size::VALUE))
                                        .text_color(colors.ink)
                                        .desired_width(ui.available_width()),
                                )
                                .accessible_name(labels[column])
                                .on_hover_text(&formatted)
                            },
                        )
                    })
                    .inner;
                if let Some(value) = value {
                    resize = Some((size, size.order[column], value));
                }
            });
        }
        self.cut_allowance_field(ui);
        self.solid_inspector(ui);
        self.measurement_inspector(ui);
        self.guide_marks_inspector(ui);
        self.chain_inspector(ui);
        self.lath_inspector(ui);
        self.compass_inspector(ui);
        self.text_entity_info(ui);
        self.selection_geometry_properties(ui, revision);
        if self
            .selected
            .iter()
            .any(|id| self.doc.model.objects.contains_key(id))
        {
            self.material_selection(ui);
        }
        if let Some((size, axis, value)) = resize {
            self.resize_selection_dimension(ui.ctx(), size.bounds, size.basis, axis, &value);
        }
    }

    fn sidebar_part_actions(&self, ui: &mut egui::Ui, id: u64) -> Option<ContextAction> {
        use crate::inspector_table::{Column, InspectorTable};

        let hidden = self.doc.model.is_hidden(id);
        let visibility = if hidden {
            (tr!("context_menu.unhide"), "eye", ContextAction::Unhide)
        } else {
            (
                tr!("context_menu.hide"),
                "eye_closed",
                ContextAction::HideFromInspector,
            )
        };
        let actions = [
            (
                tr!("context_menu.duplicate"),
                "copy",
                ContextAction::Duplicate,
            ),
            visibility,
        ];
        let editable = self.selected_part_edit_allowed(ui.ctx());
        let directly_hidden = self.doc.model.hidden.contains(&id);
        let enabled = [
            editable && !hidden,
            editable && (!hidden || directly_hidden),
        ];
        let button_height = 32.;
        let margin = 16;
        egui::Panel::bottom("inspector_part_actions")
            .exact_size(button_height + 2. * f32::from(margin) + 1.)
            .show_separator_line(true)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(
                sidebar::INSPECTOR_MARGIN + 6,
                margin,
            )))
            .show(ui, |ui| {
                let mut action = None;
                let mut table = InspectorTable::new(ui.available_width(), [Column::flex(1.); 2]);
                table.row(ui, "part_actions", |column, ui| {
                    let (label, icon, command) = actions[column];
                    let color = Palette::for_ui(ui).ink;
                    let button = icons::labeled_button(icon, label, color)
                        .corner_radius(8)
                        .min_size(egui::vec2(ui.available_width(), button_height))
                        .truncate();
                    let response = ui
                        .with_layout(
                            egui::Layout::top_down_justified(egui::Align::Center),
                            |ui| ui.add_enabled(enabled[column], button),
                        )
                        .inner;
                    if response.clicked() {
                        action = Some(command);
                    }
                });
                action
            })
            .inner
    }

    fn selection_geometry_properties(&mut self, ui: &mut egui::Ui, revision: u64) {
        let background = if !self.selected.is_empty()
            && self.doc.model.faces.len() >= 1024
            && (self.selected.len() > 256
                || self
                    .selected
                    .iter()
                    .any(|id| self.doc.model.objects.contains_key(id)))
        {
            Some(self.selection_measurements.request(
                self.document_model.shared(),
                revision,
                &self.selected,
                self.doc.model.edit_context,
                ui.ctx(),
            ))
        } else {
            None
        };
        let size = if let Some(result) = &background {
            result
                .as_ref()
                .and_then(|result| result.as_ref().ok())
                .and_then(|summary| summary.size)
        } else if !self.selected.is_empty() {
            self.solid_volume_cache.solid_selection_size_for_revision(
                &self.doc.model,
                revision,
                &self.selected,
            )
        } else {
            None
        };
        if let Some(size) = size {
            self.entity_axis_gizmo(ui, size);
            ui.add_space(4.);
        }
        if self.selected.is_empty() {
            crate::empty_state::EmptyState::new(
                tr!("app.nothing_selected"),
                tr!("app.select_an_entity_to_see_its_details"),
            )
            .show(ui);
        } else if let Some(result) = background {
            match result {
                Some(Ok(summary)) => self.background_selection_properties(ui, &summary),
                Some(Err(_)) => {
                    ui.text_weak(tr!("app.measurements_unavailable"));
                }
                None => {
                    ui.text_weak(tr!("app.calculating_measurements"));
                }
            }
        } else {
            self.face_cache
                .update_for_revision(&self.doc.model, revision);
            let entities = self.doc.model.expand_entities(&self.selected);
            let edges = entities
                .iter()
                .filter(|id| self.doc.model.edges.contains_key(id))
                .count();
            let faces = entities
                .iter()
                .filter(|id| self.doc.model.faces.contains_key(id))
                .count();
            let dimensions = entities
                .iter()
                .filter(|id| self.doc.model.dimensions.contains_key(id))
                .count();
            let texts = entities
                .iter()
                .filter(|id| self.doc.model.texts.contains_key(id))
                .count();
            let guides = entities
                .iter()
                .filter(|id| self.doc.model.guides.contains_key(id))
                .count();
            let has_objects = self
                .selected
                .iter()
                .any(|id| self.doc.model.objects.contains_key(id));
            let selection = if has_objects {
                tr!("app.selection_entities", count = self.selected.len())
            } else if dimensions > 0 || texts > 0 || guides > 0 {
                let mut parts = vec![];
                if edges > 0 {
                    parts.push(tr!("app.selection_edges", count = edges));
                }
                if faces > 0 {
                    parts.push(tr!("app.selection_faces", count = faces));
                }
                if dimensions > 0 {
                    parts.push(tr!("app.selection_dimensions", count = dimensions));
                }
                if texts > 0 {
                    parts.push(tr!("app.selection_text_labels", count = texts));
                }
                if guides > 0 {
                    parts.push(tr!("app.selection_guides", count = guides));
                }
                parts.join(tr!("app.selection_separator"))
            } else if faces == 0 {
                tr!("app.selection_edges", count = edges)
            } else if edges == 0 {
                tr!("app.selection_faces", count = faces)
            } else {
                tr!(
                    "app.edge_and_face_selection",
                    tr!("app.selection_edges", count = edges),
                    tr!("app.selection_faces", count = faces)
                )
            };
            if self.selected.len() != 1 || !has_objects {
                ui.text_label(
                    RichText::new(tr!("app.selected", selection = selection))
                        .size(text_size::VALUE)
                        .semibold(),
                );
                ui.add_space(12.);
            }
            if (self.selected.len() != 1 || !has_objects)
                && self.doc.model.selection_locked(&self.selected)
            {
                ui.text_label(RichText::new(tr!("app.locked")).color(self.axis_color(Axis::Z)));
            }
            if edges > 0 {
                let length: f64 = entities
                    .iter()
                    .filter_map(|id| self.doc.model.edges.get(id))
                    .map(|edge| self.doc.model.edge_length(edge))
                    .sum();
                Self::property_row(
                    ui,
                    if edges == 1 {
                        tr!("app.length")
                    } else {
                        tr!("app.total_edge_length")
                    },
                    &self.doc.display.units.format_length(length),
                );
            }
            if faces > 0 {
                let area: f64 = entities
                    .iter()
                    .filter_map(|id| self.doc.model.faces.get(id))
                    .map(|f| self.face_cache.get(f.id).area)
                    .sum();
                Self::property_row(
                    ui,
                    tr!("app.surface_area"),
                    &self.doc.display.units.format_area(area),
                );
                let side_lengths = |ring: &[u64]| {
                    (0..ring.len())
                        .map(|i| {
                            self.doc.model.vertices[&ring[i]].position.distance(
                                self.doc.model.vertices[&ring[(i + 1) % ring.len()]].position,
                            )
                        })
                        .collect::<Vec<_>>()
                };
                let selected_faces: Vec<_> = entities
                    .iter()
                    .filter_map(|id| self.doc.model.faces.get(id))
                    .collect();
                let perimeter: f64 = selected_faces
                    .iter()
                    .flat_map(|face| std::iter::once(&face.vertices).chain(face.holes.iter()))
                    .flat_map(|ring| side_lengths(ring))
                    .sum();
                Self::property_row(
                    ui,
                    if faces == 1 {
                        tr!("app.perimeter")
                    } else {
                        tr!("app.total_perimeter")
                    },
                    &self.doc.display.units.format_length(perimeter),
                );
            }
            if self.selected.len() == 1
                && let Some(&id) = self.selected.first()
                && self.doc.model.objects.contains_key(&id)
                && let Ok(volume) = self.solid_volume_cache.volume(&self.doc.model, id)
            {
                Self::property_row(
                    ui,
                    tr!("app.volume"),
                    &self.doc.display.units.format_volume(volume),
                );
            }
        }
    }

    fn property(ui: &mut egui::Ui, label: &str, value: &str) {
        Self::property_row(ui, label, value);
        ui.add_space(3.);
    }

    fn background_selection_properties(
        &self,
        ui: &mut egui::Ui,
        s: &selection_measurements::Summary,
    ) {
        let has_objects = self
            .selected
            .iter()
            .any(|id| self.doc.model.objects.contains_key(id));
        if self.selected.len() != 1 || !has_objects {
            let selection = if has_objects {
                tr!("app.selection_entities", count = self.selected.len())
            } else if s.dimensions > 0 || s.texts > 0 || s.guides > 0 {
                let mut parts = Vec::new();
                if s.edges > 0 {
                    parts.push(tr!("app.selection_edges", count = s.edges));
                }
                if s.faces > 0 {
                    parts.push(tr!("app.selection_faces", count = s.faces));
                }
                if s.dimensions > 0 {
                    parts.push(tr!("app.selection_dimensions", count = s.dimensions));
                }
                if s.texts > 0 {
                    parts.push(tr!("app.selection_text_labels", count = s.texts));
                }
                if s.guides > 0 {
                    parts.push(tr!("app.selection_guides", count = s.guides));
                }
                parts.join(tr!("app.selection_separator"))
            } else if s.faces == 0 {
                tr!("app.selection_edges", count = s.edges)
            } else if s.edges == 0 {
                tr!("app.selection_faces", count = s.faces)
            } else {
                tr!(
                    "app.edge_and_face_selection",
                    tr!("app.selection_edges", count = s.edges),
                    tr!("app.selection_faces", count = s.faces)
                )
            };
            ui.text_label(
                RichText::new(tr!("app.selected", selection = selection))
                    .size(text_size::VALUE)
                    .semibold(),
            );
            ui.add_space(12.);
        }
        if (self.selected.len() != 1 || !has_objects)
            && self.doc.model.selection_locked(&self.selected)
        {
            ui.text_label(RichText::new(tr!("app.locked")).color(self.axis_color(Axis::Z)));
        }
        let units = &self.doc.display.units;
        if s.edges > 0 {
            Self::property_row(
                ui,
                if s.edges == 1 {
                    tr!("app.length")
                } else {
                    tr!("app.total_edge_length")
                },
                &units.format_length(s.length),
            );
        }
        if s.faces > 0 {
            Self::property_row(ui, tr!("app.surface_area"), &units.format_area(s.area));
            Self::property_row(
                ui,
                if s.faces == 1 {
                    tr!("app.perimeter")
                } else {
                    tr!("app.total_perimeter")
                },
                &units.format_length(s.perimeter),
            );
        }
        if let Some(volume) = s.volume {
            Self::property_row(ui, tr!("app.volume"), &units.format_volume(volume));
        }
    }
    fn property_row(ui: &mut egui::Ui, label: &str, value: &str) {
        let colors = Palette::for_ui(ui);
        crate::inspector_table::inspector_field(
            ui,
            ("property", label),
            RichText::new(label)
                .size(text_size::SECONDARY)
                .color(colors.muted),
            |ui| {
                ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                    ui.add(
                        crate::natural_text::Label::new(
                            RichText::new(value).monospace().size(text_size::SECONDARY),
                        )
                        .wrap(),
                    )
                })
                .inner
            },
        );
    }

    fn inspector_panel(&mut self, ui: &mut egui::Ui) {
        use sidebar::InspectorSide;

        self.connection_sidebar_selection(ui.ctx());
        self.reveal_router_section(ui.ctx());
        self.begin_inspector_layout(ui);
        if !self.inspector {
            self.cancel_inspector_drag(ui.ctx());
        }
        let show_fasteners = fasteners::AVAILABLE && self.fasteners.open;
        let left_empty = self.inspector_layout.is_empty(InspectorSide::Left);
        let right_empty = !show_fasteners
            && self.selected_part_id().is_none()
            && self.inspector_layout.is_empty(InspectorSide::Right);
        let dragging = self.inspector_layout.is_dragging();
        let show_left = !left_empty || dragging;
        let show_right = !right_empty || dragging;
        let width = ui.available_width();
        if width >= 900. || (show_fasteners && width >= 3. * MIN_INSPECTOR_WIDTH) {
            let minimum_width = |empty: bool| {
                if !empty {
                    MIN_INSPECTOR_WIDTH
                } else if dragging {
                    EMPTY_INSPECTOR_WIDTH
                } else {
                    0.
                }
            };
            let left_min = minimum_width(left_empty);
            let right_min = minimum_width(right_empty);
            let width_budget = (width - 300.).max(left_min + right_min);
            let left_width = if show_left {
                self.docked_inspector_panel(
                    ui,
                    InspectorSide::Left,
                    width_budget - right_min,
                    left_empty,
                )
            } else {
                0.
            };
            if show_right {
                self.docked_inspector_panel(
                    ui,
                    InspectorSide::Right,
                    width_budget - left_width,
                    right_empty,
                );
            }
        } else {
            let mut open = self.inspector;
            egui::Window::new(tr!("app.inspector"))
                .id(egui::Id::unique("Inspector"))
                .frame(egui::Frame::window(ui.style()).fill(Palette::sidebar_fill(ui)))
                .open(&mut open)
                .interactable(self.inspector)
                .default_width(560.)
                .min_width((width - 24.).clamp(0., 2. * MIN_INSPECTOR_WIDTH + 8.))
                .default_height(560.)
                .default_pos(egui::pos2(90., 120.))
                .show(ui.ctx(), |ui| {
                    if !self.inspector {
                        let opacity = ui.opacity();
                        ui.disable();
                        ui.set_opacity(opacity);
                    }
                    let rect = ui.available_rect_before_wrap();
                    let gap = if show_left && show_right { 8. } else { 0. };
                    let available = (rect.width() - gap).max(0.);
                    let empty_width = EMPTY_INSPECTOR_WIDTH.min(available / 2.);
                    let left_width = if !show_left {
                        0.
                    } else if !show_right {
                        available
                    } else if left_empty {
                        empty_width
                    } else if right_empty {
                        available - empty_width
                    } else {
                        available / 2.
                    };
                    let mut left = rect;
                    left.set_width(left_width);
                    let mut right = rect;
                    right.min.x = left.right() + gap;
                    for (side, rect, show) in [
                        (InspectorSide::Left, left, show_left),
                        (InspectorSide::Right, right, show_right),
                    ] {
                        if !show {
                            continue;
                        }
                        let mut child =
                            ui.new_child(egui::UiBuilder::new().id_salt(side).max_rect(rect));
                        child.set_clip_rect(rect.intersect(ui.clip_rect()));
                        self.sidebar_contents(&mut child, side);
                    }
                    ui.allocate_rect(rect, Sense::hover());
                });
            if self.inspector && !open {
                self.inspector = false;
                self.cancel_inspector_drag(ui.ctx());
                ui.ctx().request_repaint();
            }
        }
        self.finish_inspector_layout(ui);
    }

    fn docked_inspector_panel(
        &mut self,
        ui: &mut egui::Ui,
        side: sidebar::InspectorSide,
        maximum_width: f32,
        empty: bool,
    ) -> f32 {
        use sidebar::InspectorSide;

        let (panel, preferred_width) = match side {
            InspectorSide::Left => (
                egui::Panel::left("inspector_left"),
                self.left_inspector_width,
            ),
            InspectorSide::Right => (egui::Panel::right("inspector"), self.inspector_width),
        };
        let maximum_width = maximum_width.clamp(MIN_INSPECTOR_WIDTH, MAX_INSPECTOR_WIDTH);
        let width = if empty {
            EMPTY_INSPECTOR_WIDTH
        } else {
            preferred_width.clamp(MIN_INSPECTOR_WIDTH, maximum_width)
        };
        let rect = sidebar::show_docked_sidebar(ui, panel, width, self.inspector, |ui| {
            self.sidebar_contents(ui, side);
        });
        let Some(rect) = rect.filter(|_| self.inspector && !empty) else {
            // Keep the width budget stable while the visible portion changes.
            return width;
        };
        let (edge, direction, preferred_width) = match side {
            InspectorSide::Left => (rect.right(), 1., &mut self.left_inspector_width),
            InspectorSide::Right => (rect.left(), -1., &mut self.inspector_width),
        };
        let grab = ui.style().interaction.resize_grab_radius_side;
        let handle = Rect::from_min_max(
            egui::pos2(edge - grab, rect.top()),
            egui::pos2(edge + grab, rect.bottom()),
        );
        let resize = ui.interact(
            handle,
            ui.scope_id().with(("inspector_resize", side)),
            Sense::click_and_drag(),
        );
        if resize.hovered() || resize.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if resize.dragged() {
            *preferred_width = (rect.width()
                + direction * ui.input(|input| input.pointer.delta().x))
            .clamp(MIN_INSPECTOR_WIDTH, maximum_width);
            ui.ctx().request_repaint();
        }
        width
    }

    fn sidebar_contents(&mut self, ui: &mut egui::Ui, side: sidebar::InspectorSide) {
        if self.design_exploded() {
            ui.disable();
        }
        let part = if side == sidebar::InspectorSide::Right {
            self.selected_part_id()
        } else {
            None
        };
        if side == sidebar::InspectorSide::Right
            && (part.is_some() || self.selected.is_empty() && !self.inspector_layout.is_empty(side))
        {
            self.sidebar_selection_heading(ui, part);
        }
        let action = part.and_then(|id| self.sidebar_part_actions(ui, id));
        if side == sidebar::InspectorSide::Right && fasteners::AVAILABLE && self.fasteners.open {
            self.automatic_fasteners_sidebar(ui);
        } else {
            self.inspector_contents(ui, side);
        }
        if let Some(action) = action
            && self.selected_part_id() == part
        {
            self.context_action(ui.ctx(), action);
            ui.ctx().request_repaint();
        }
    }

    fn design_machining_geometry(&self, id: u64) -> bool {
        self.main_section == MainSection::Design
            && (self.doc.model.routes.contains_key(&id) || self.shaping_lists.owns_drill_geometry(id))
    }

    fn prune_design_machining_selection(&mut self, ctx: &egui::Context) {
        if self.main_section != MainSection::Design || self.selected.is_empty() {
            return;
        }
        let revision = self.document_revision(ctx);
        self.shaping_lists.update_drills(&self.doc.model, revision);
        let routes = &self.doc.model.routes;
        let shaping = &self.shaping_lists;
        self.selected.retain(|id| !routes.contains_key(id) && !shaping.owns_drill_geometry(*id));
    }

    fn erase_target(&mut self, pos: Pos2) -> Option<u64> {
        let pixel = dv(pos - self.viewport.min);
        let size = dv(self.viewport.size());
        if self.main_section == MainSection::Design {
            let id = self.pick_at(pixel, size, true)?;
            return (!self.doc.model.is_locked(id)).then_some(id);
        }
        let id = self.pick_at(pixel, size, false).or_else(|| {
            self.picking_cache
                .nearest(
                    &self.face_cache,
                    &self.entity_cache,
                    self.doc.camera.ray(pixel, size),
                    false,
                )
                .and_then(|(id, _, _)| self.entity_cache.get(id).context)
        })?;
        (!self.doc.model.is_locked(id)).then_some(id)
    }
    fn sweep_erase(&mut self, from: Pos2, to: Pos2) -> BTreeSet<u64> {
        let a = dv(from - self.viewport.min);
        let b = dv(to - self.viewport.min);
        let size = dv(self.viewport.size());
        if from == to && self.protected_machining_at(a, size) {
            return BTreeSet::new();
        }
        self.prepare_picking();
        let design = self.main_section == MainSection::Design;
        let routes = &self.doc.model.routes;
        let shaping = &self.shaping_lists;
        let mut ids = self.picking_cache.sweep_edges(
            &self.doc.model,
            &self.face_cache,
            &self.entity_cache,
            &self.doc.camera,
            size,
            a,
            b,
            9.,
            |id| !design || (!routes.contains_key(&id) && !shaping.owns_drill_geometry(id)),
        );
        if self.doc.display.guides {
            ids.extend(self.doc.model.guides.iter().filter_map(|(id, guide)| {
                if self.doc.model.is_hidden(*id) || self.doc.model.is_locked(*id) {
                    return None;
                }
                let hit = if !guide.is_point() {
                    guide
                        .screen_lines(&self.doc.camera, size)
                        .into_iter()
                        .any(|(c, d)| selection::segment_distance(a, b, c, d) < 9.)
                } else {
                    self.doc
                        .camera
                        .project(guide.origin, size)
                        .is_some_and(|p| selection::distance_to_segment(p, a, b) < 9.)
                };
                hit.then(|| self.doc.model.entity_in_context(*id)).flatten()
            }));
        }
        // Boundary crossings are handled by the edge sweep. Pick interiors
        // explicitly so clicks and strokes contained within a face work too.
        if let Some(id) = self.erase_target(from) {
            ids.insert(id);
        }
        if to != from {
            if let Some(id) = self.erase_target(to) {
                ids.insert(id);
            }
        }
        ids
    }
    fn picking_revision(&mut self) -> u64 {
        #[cfg(not(test))]
        let validated = self.ui_frame.is_some() && !self.document_model_dirty;
        #[cfg(test)]
        let validated = self.ui_frame.is_some()
            && self.ui_frame == self.document_model_frame
            && !self.document_model_dirty;
        if validated {
            self.document_model.revision()
        } else {
            self.refresh_document_snapshot(self.ui_frame)
        }
    }

    fn prepare_picking(&mut self) {
        #[cfg(test)]
        {
            self.picking_preparations += 1;
        }
        let revision = self.picking_revision();
        self.entity_cache
            .update_for_revision(&self.doc.model, revision);
        self.face_cache
            .update_for_revision(&self.doc.model, revision);
        if self.main_section == MainSection::Design {
            self.shaping_lists.update_drills(&self.doc.model, revision);
        }
        self.picking_cache.set_display(&self.doc.display);
        self.picking_cache.update(&self.face_cache);
    }
    // Call after prepare_picking so inference shares the viewport's cached
    // planes and spatial hierarchy instead of rebuilding every face per target.
    fn snap_targets(&self) -> benchup_core::inference::SnapTargets {
        benchup_core::inference::SnapTargets {
            measurements: self.snap_to_measurements,
            // A lath held by a pin must not catch itself; `construction_snap` finds the other guides.
            guides: self.snap_to_guide && self.doc.display.guides && self.lath_drag.is_none(),
            edges: self.snap_to_edge,
            faces: self.snap_to_face,
            face_centers: self.snap_to_face_center,
            only_visible: self.snap_only_visible,
        }
    }
    // Keep the legacy document flag compatible with older clients. The
    // target preferences are the controls; there is no separate master switch.
    fn sync_geometry_snapping(&mut self) {
        self.doc.snap_to_geometry = self.snap_to_edge
            || self.snap_to_face
            || self.snap_to_face_center
            || self.snap_to_measurements;
    }
    fn infer_snap(
        &self,
        pos: Pos2,
        start: Option<DVec3>,
        lock: Option<Axis>,
        axes: bool,
    ) -> Option<Snap> {
        let constraint = lock.map(|axis| {
            self.plane_lock()
                .map_or(AxisConstraint::Axis(axis), AxisConstraint::Plane)
        });
        let base = benchup_core::inference::infer_with_constraint(
            &self.doc.model,
            &self.doc.camera,
            dv(self.viewport.size()),
            dv(pos - self.viewport.min),
            start,
            constraint,
            self.doc.snap_to_geometry,
            axes,
            Some(
                &self
                    .picking_cache
                    .snap_query(&self.face_cache, &self.entity_cache)
                    .excluding(self.modeling.as_ref().map(|edit| &edit.snap_excluded))
                    .perpendicular_to(
                        self.modeling
                            .as_ref()
                            .filter(|_| self.tool == Tool::PushPull)
                            .map(|edit| edit.direction),
                    )
                    .occluding_translated_face(
                        self.modeling
                            .as_ref()
                            .filter(|_| self.tool == Tool::PushPull && self.snap_only_visible)
                            .and_then(|edit| {
                                // Use this pointer's free preview, before a hidden
                                // reference can pull the cap back onto itself.
                                let mut value = Self::push_pull_pointer_value(
                                    edit,
                                    &self.doc.camera,
                                    self.viewport,
                                    pos,
                                );
                                if self.snap_to_grid {
                                    let spacing = grid::configured_spacing(
                                        &self.doc.camera,
                                        &self.doc.display,
                                    );
                                    value = (value / spacing).round() * spacing;
                                }
                                edit.face.map(|id| (id, edit.direction * value))
                            }),
                    ),
            ),
            self.snap_targets(),
        );
        if base.is_some_and(|snap| {
            matches!(
                snap.kind,
                Inference::Endpoint
                    | Inference::Midpoint
                    | Inference::FaceCenter
                    | Inference::Origin
                    | Inference::OnEdge
                    | Inference::Crossing
            )
        }) {
            base
        } else {
            self.construction_snap(pos, start, constraint).or(base)
        }
    }
    fn rendered_joint_pose(&self) -> Option<renderer::JointPose> {
        self.scene_cache.joint_pose.filter(|pose| {
            self.tool == Tool::Orbit && self.joinery_edit_members() == Some(pose.members)
        })
    }

    fn pick_at(&mut self, pixel: DVec2, size: DVec2, include_faces: bool) -> Option<u64> {
        let hit = self.pick_viewport_hit(pixel, size, include_faces)?;
        (!self.protected_machining_hit(hit)).then_some(hit.target)
    }

    fn protected_machining_hit(&self, hit: crate::picking::PickHit) -> bool {
        self.main_section == MainSection::Design
            && (hit.profile || self.design_machining_geometry(hit.primitive))
    }

    fn protected_machining_at(&mut self, pixel: DVec2, size: DVec2) -> bool {
        if self.main_section != MainSection::Design {
            return false;
        }
        let revision = self.picking_revision();
        self.shaping_lists.update_drills(&self.doc.model, revision);
        if self.doc.model.routes.is_empty() && !self.shaping_lists.has_drill_geometry() {
            return false;
        }
        self.pick_viewport_hit(pixel, size, true)
            .is_some_and(|hit| self.protected_machining_hit(hit))
    }

    fn pick_viewport_hit(
        &mut self,
        pixel: DVec2,
        size: DVec2,
        include_faces: bool,
    ) -> Option<crate::picking::PickHit> {
        if let Some(pose) = self.rendered_joint_pose() {
            return self
                .render_picking_cache
                .joint_hit(
                    &self.render_face_cache,
                    &self.render_entity_cache,
                    self.doc.camera.ray(pixel, size),
                    pose,
                )
                .map(|(member, _)| crate::picking::PickHit::entity(member));
        }
        if self.doc.display.guides
            && matches!(
                self.tool,
                Tool::Select | Tool::Move | Tool::Rotate | Tool::Scale | Tool::Erase
            )
            && let Some(id) =
                selection::pick_guide(&self.doc.model, &self.doc.camera, size, pixel, 8.)
        {
            return Some(crate::picking::PickHit::entity(id));
        }
        // Select and move the visible machined boards, retaining their source object IDs.
        let design = self.main_section == MainSection::Design;
        let annotations = !design
            || !matches!(self.tool, Tool::Erase | Tool::PushPull | Tool::Offset | Tool::Paint);
        if (matches!(self.tool, Tool::Select | Tool::Move | Tool::Rotate | Tool::Scale)
            || (design && include_faces && !self.doc.model.routes.is_empty()))
            && self.doc.model.has_machining()
        {
            if design {
                let revision = self.picking_revision();
                self.shaping_lists.update_drills(&self.doc.model, revision);
            }
            let scope = self.main_section.joinery_scope(&self.doc.model);
            return self.joinery_geometry.pick(
                &self.doc.model,
                scope,
                &self.doc.camera,
                &self.doc.display,
                size,
                pixel,
                include_faces,
                annotations,
            );
        }
        self.prepare_picking();
        self.picking_cache.pick_hit(
            &self.doc.model,
            &self.face_cache,
            &self.entity_cache,
            &self.doc.camera,
            size,
            pixel,
            8.,
            include_faces,
            annotations,
        )
    }
    fn modeling_face_hover(&mut self, pos: Pos2) -> Option<u64> {
        let edit = self.modeling.as_ref()?;
        let source = edit.preview.as_ref().unwrap_or(&self.doc.model);
        let model = edit.face
            .filter(|_| self.tool == Tool::PushPull && !source.connections.is_empty())
            .and_then(|face| self.joinery_geometry.pull_preview(source, edit.base.parent(face)))
            .unwrap_or(source);
        // Hit the same geometry that is drawn, after updating this pointer's
        // preview. Reuse the render caches so caps, walls and holes all occlude
        // correctly without a second scene triangulation or CPU projection.
        let revision = self.render_model.update(model);
        self.render_face_cache.update_for_revision(model, revision);
        self.render_entity_cache
            .update_for_revision(model, revision);
        self.render_picking_cache.set_display(&self.doc.display);
        self.render_picking_cache.update(&self.render_face_cache);
        let ray = self
            .doc
            .camera
            .ray(dv(pos - self.viewport.min), dv(self.viewport.size()));
        self.render_picking_cache
            .nearest(
                &self.render_face_cache,
                &self.render_entity_cache,
                ray,
                false,
            )
            .and_then(|(id, _, _)| {
                // An uneditable foreground group still blocks faces behind it.
                // A selected single-face group can be edited without opening it.
                let context = self.render_entity_cache.get(id).context;
                (context == Some(id) || context.is_some_and(|id| self.selected.contains(&id)))
                    .then_some(id)
            })
    }

    fn update_pointer(&mut self, pos: Pos2) {
        if self.tool == Tool::Orbit && self.setting_orbit_focus && !self.navigating() {
            self.hover = self.pick_at(dv(pos - self.viewport.min), dv(self.viewport.size()), true);
            self.flip_hover = None;
            return;
        }
        // Navigation and selection rectangles do not need hover queries.
        // Keep their feedback responsive on large imported models.
        let selecting_box = self.gesture.as_ref().is_some_and(|gesture| {
            matches!(gesture.kind, GestureKind::Select { .. })
                && gesture.start.distance(gesture.last) > 4.
        });
        if self.tool == Tool::Orbit || self.navigating() || selecting_box {
            self.hover = None;
            self.flip_hover = None;
            if self.tool == Tool::GrainDirection {
                self.snap = None;
            }
            return;
        }
        if self.constraint_badge_at(pos) {
            self.hover = None;
            return;
        }
        if self.pending_relation.is_some() {
            self.hover = self.relation_edge_at(pos, false);
            self.flip_hover = None;
            return;
        }
        if self.modeling.is_some() && matches!(self.tool, Tool::Move | Tool::Rotate | Tool::Scale) {
            self.hover = None;
            self.update_modeling(pos);
            return;
        }
        if self.modeling.is_some() && matches!(self.tool, Tool::PushPull | Tool::Offset) {
            self.update_modeling(pos);
            self.hover = self.modeling_face_hover(pos);
            return;
        }
        if self.modeling.is_none() && matches!(self.tool, Tool::PushPull | Tool::Offset) {
            let anchor = self.face_anchor_snap(pos);
            self.hover = anchor.map(|(id, _)| id);
            self.snap = anchor
                .filter(|(id, _)| !self.doc.model.is_locked(*id))
                .map(|(_, snap)| snap)
                .or_else(|| self.selection_anchor_snap(pos));
            return;
        }
        if self.update_sketch_thickness(pos) {
            return;
        }
        let local = dv(pos - self.viewport.min);
        let size = dv(self.viewport.size());
        if self.tool == Tool::Scale
            && self.paste_preview.is_none()
            && let Some(grip) = self.scale_grip_in_view(pos, self.viewport)
        {
            self.hover = None;
            self.snap = Some(Snap {
                point: grip.point,
                kind: Inference::Endpoint,
            });
            return;
        }
        if self.tool == Tool::GrainDirection && self.paste_preview.is_none() {
            if self.material_grain_preset().is_some() {
                self.hover = self.material_part_at(self.doc.camera.ray(local, size));
                self.snap = None;
            } else {
                self.update_grain_pointer(pos);
            }
            return;
        }
        if self.tool == Tool::Router && self.paste_preview.is_none() {
            if self.drilling() {
                let hit = self.drill_target(pos);
                self.hover = hit.map(|(id, _)| id);
                self.snap = hit.map(|(_, snap)| snap);
                return;
            }
            self.hover = self.router_edge_at(pos);
            self.snap = None;
            return;
        }
        if self.tool == Tool::Clean && self.paste_preview.is_none() {
            self.hover = self.drill_at(pos).or_else(|| self.shaped_edge_at(pos));
            self.snap = None;
            return;
        }
        if self.tool == Tool::WoodGlue && self.paste_preview.is_none() {
            self.hover = self.wood_glue_face_at(pos);
            self.snap = None;
            return;
        }
        self.hover = if self.tool == Tool::Erase {
            self.erase_target(pos)
        } else if self.tool == Tool::Paint {
            if self.paint_target == PaintTarget::Face && self.protected_machining_at(local, size) {
                self.hover = None;
                return;
            }
            self.prepare_picking();
            self.picking_cache
                .nearest(
                    &self.face_cache,
                    &self.entity_cache,
                    self.doc.camera.ray(local, size),
                    false,
                )
                .and_then(|(id, _, _)| {
                    if self.paint_target != PaintTarget::Face {
                        self.doc
                            .model
                            .entity_in_context(id)
                            .filter(|id| self.doc.model.objects.contains_key(id))
                    } else {
                        (!self.design_machining_geometry(id)).then_some(id)
                    }
                })
        } else if matches!(
            self.tool,
            Tool::Select | Tool::Move | Tool::Rotate | Tool::Scale
        ) || self.tool.is_solid()
        {
            self.pick_at(local, size, true)
        } else {
            self.pick_at(local, size, false)
        };
        if self.tool == Tool::Select && self.main_section == MainSection::Shaping
            && let Some(id) = self.drill_at(pos)
        {
            self.hover = Some(id);
        } else if self.tool == Tool::Select
            && self.main_section != MainSection::Design
            && !self.doc.model.routes.is_empty()
            && let Some(edge) = self.selected_route_at(pos)
        {
            self.hover = Some(edge);
        }
        if self.tool == Tool::Flip {
            self.flip_hover = self.flip_plane_at(pos);
        }
        if self.tool.is_measuring() {
            self.update_measurement(pos);
        }
        if matches!(self.tool, Tool::Move | Tool::Rotate | Tool::Scale)
            && self.modeling.is_none()
            && self.paste_preview.is_none()
        {
            // Match the first click's anchor query, before geometry starts moving.
            self.snap = self.selection_anchor_snap(pos);
        }
        if self.tool.is_drawing() || self.paste_preview.is_some() {
            self.picking_cache.prepare_snapping(
                &self.doc.model,
                &self.face_cache,
                &self.entity_cache,
                &self.doc.camera,
                size,
            );
            self.snap = self.infer_snap(
                pos,
                if self.paste_preview.is_some() {
                    None
                } else {
                    self.line_start
                },
                if self.paste_preview.is_some() {
                    None
                } else {
                    self.lock
                },
                self.doc.snap_to_axes,
            );
            if self.drawing.is_some() && self.paste_preview.is_none() {
                if self.lock.is_none()
                    && let Some(drawing) = &mut self.drawing
                {
                    // Inferred planes belong to the current snap only. Start
                    // each query on the original plane so leaving a target
                    // restores it without moving earlier freehand samples.
                    drawing.set_normal(drawing.surface_normal);
                }
                self.snap = self.drawing_snap(pos);
                self.align_drawing_plane();
            }
            self.update_drawing_inference(pos);
            if self.paste_preview.is_none() {
                self.align_drawing_plane();
            }
            self.apply_grid_snap();
            if let (Some(preview), Some(snap)) = (&mut self.paste_preview, self.snap) {
                preview.point = snap.point;
            }
        }
        if self.modeling.is_some() {
            self.update_modeling(pos);
        }
    }
    fn refresh_snap(&mut self, ctx: &egui::Context) {
        if self.tool == Tool::Line {
            if let Some(pos) = ctx
                .input(|i| i.pointer.hover_pos())
                .filter(|pos| self.viewport.contains(*pos))
            {
                self.update_pointer(pos);
            }
        }
    }
    fn preview_alignment(&self) -> Option<Axis> {
        if self.single_axis_lock().is_some() {
            return self.single_axis_lock();
        }
        if !self.doc.snap_to_axes {
            return None;
        }
        let delta = self.snap?.point - self.trace_start()?;
        if delta.length() < 1e-7 {
            return None;
        }
        [Axis::X, Axis::Y, Axis::Z]
            .into_iter()
            .find(|axis| delta.cross(axis.vector()).length() < 1e-7)
    }
    fn trace_start(&self) -> Option<DVec3> {
        self.line_start
            .or(self.grain_anchor.as_ref().map(|anchor| anchor.point))
    }
    fn orbit_center(&mut self) -> DVec3 {
        self.orbit_center_at(None)
    }
    /// The orbit pivot; `cursor` is the pointer position where an orbit gesture starts.
    fn orbit_center_at(&mut self, cursor: Option<Pos2>) -> DVec3 {
        if let Some(center) = self.stage_orbit_center() {
            return center;
        }
        // The surface point under the pointer; empty space (or the compass) falls back to the model center.
        if self.orbit_origin == sidebar::OrbitOrigin::Cursor
            && let Some(point) = cursor.and_then(|pos| self.surface_under(pos))
        {
            return point;
        }
        let inspection = self.checking_design().then(|| self.checks.inspection_model()).flatten();
        match self.orbit_origin {
            sidebar::OrbitOrigin::Focused => {
                return self.doc.orbit_focus.unwrap_or(self.doc.camera.target);
            }
            sidebar::OrbitOrigin::World => return DVec3::ZERO,
            sidebar::OrbitOrigin::View => return self.doc.camera.target,
            sidebar::OrbitOrigin::Selection => {
                let selection = if self.checking_design() {
                    self.checks.orbit_selection().unwrap_or(&self.selected)
                } else {
                    &self.selected
                };
                let model = inspection.unwrap_or(&self.doc.model);
                if let Some((lo, hi)) = model.selection_bounds(selection) {
                    return (lo + hi) * 0.5;
                }
                // An empty selection falls back to the visible model center.
            }
            sidebar::OrbitOrigin::VisibleModel | sidebar::OrbitOrigin::Cursor => {}
        }

        if let Some((lo, hi)) = inspection.and_then(Model::bounds) {
            return (lo + hi) * 0.5;
        }

        // Match the renderer's inherited object/tag visibility, including the
        // options that reveal hidden objects and geometry. Prepare it once at
        // the start of an orbit; keep the pivot fixed throughout the gesture.
        let model = &self.doc.model;
        self.entity_cache.update(model);
        let entities = &self.entity_cache;
        let display = &self.doc.display;
        let points = model
            .edges
            .values()
            .filter(|edge| entities.get(edge.id).displayed(display))
            .flat_map(|edge| {
                let (a, b) = model.points(edge);
                [a, b]
            })
            .chain(
                model
                    .faces
                    .values()
                    .filter(|face| entities.get(face.id).displayed(display))
                    .flat_map(|face| {
                        face.vertices
                            .iter()
                            .chain(face.holes.iter().flatten())
                            .map(|id| model.vertices[id].position)
                    }),
            )
            .chain(
                model
                    .dimensions
                    .values()
                    .filter(|d| display.dimensions && entities.get(d.id).displayed(display))
                    .flat_map(|d| d.annotation_points(model)),
            );
        let mut points = points.chain(
            model
                .texts
                .values()
                .filter(|t| entities.get(t.id).displayed(display))
                .flat_map(|t| t.layout(model)),
        );
        let Some(first) = points.next() else {
            return DVec3::ZERO;
        };
        let (lo, hi) = points.fold((first, first), |(lo, hi), point| {
            (lo.min(point), hi.max(point))
        });
        (lo + hi) * 0.5
    }

    /// Space + left drag is moving the view.
    fn panning(&self) -> bool {
        self.gesture.as_ref().is_some_and(|g| matches!(g.kind, GestureKind::Pan))
    }

    fn navigating(&self) -> bool {
        self.drawing_orbit_down
            || self.pan_key_down
            || self.gesture.as_ref().is_some_and(|g| {
                matches!(
                    g.kind,
                    GestureKind::Navigate { .. }
                        | GestureKind::Pan
                        | GestureKind::Compass { dragged: true, .. }
                )
            })
    }

    fn drawing_orbit_modifier(&self, modifiers: egui::Modifiers) -> bool {
        (self.tool.is_drawing() || self.tool == Tool::GrainDirection)
            && (modifiers.ctrl || modifiers.command || modifiers.mac_cmd)
    }

    /// Hover navigation: Ctrl/Cmd while drawing, or a held V from any tool.
    fn hover_orbit_active(&self, modifiers: egui::Modifiers) -> bool {
        self.orbit_key_down || self.drawing_orbit_modifier(modifiers)
    }

    fn update_drawing_orbit(&mut self, modifiers: egui::Modifiers) {
        let down = self.hover_orbit_active(modifiers);
        if down != self.drawing_orbit_down {
            self.drawing_orbit_down = down;
            self.drawing_orbit_pivot = None;
            if let Some(gesture) = &mut self.gesture {
                // An interrupted click or drag must not place geometry,
                // change the selection, or apply an edit on release.
                if down
                    && !matches!(
                        gesture.kind,
                        GestureKind::Navigate { .. }
                            | GestureKind::Pan
                            | GestureKind::Compass { .. }
                            | GestureKind::Freehand { .. }
                            | GestureKind::DrawingNavigate
                    )
                {
                    gesture.kind = GestureKind::DrawingNavigate;
                }
                if down && let GestureKind::Freehand { paused } = &mut gesture.kind {
                    *paused = true;
                }
            }
        }
        if down {
            self.hover = None;
            self.flip_hover = None;
            if self.tool == Tool::GrainDirection {
                self.snap = None;
            }
        }
    }

    fn navigate(
        &mut self,
        ctx: &egui::Context,
        delta: DVec2,
        pivot: &mut Option<DVec3>,
        button: Option<egui::PointerButton>,
    ) {
        if self
            .general_settings
            .navigation_pans(button, ctx.input(|i| i.modifiers.shift))
        {
            self.pan_viewport(delta);
            *pivot = None;
        } else if delta != DVec2::ZERO {
            if pivot.is_none() {
                let cursor = ctx.input(|i| i.pointer.latest_pos());
                *pivot = Some(self.orbit_center_at(cursor));
            }
            self.orbit_viewport(delta, pivot);
        }
        self.camera_changed(ctx);
    }

    fn pan_viewport(&mut self, delta: DVec2) {
        self.doc.camera.pan(
            delta * self.general_settings.mouse_pan_speed(),
            self.viewport.height() as f64,
        );
    }

    fn orbit_viewport(&mut self, delta: DVec2, pivot: &mut Option<DVec3>) {
        let center = self
            .stage_orbit_center()
            .unwrap_or_else(|| *pivot.get_or_insert_with(|| self.orbit_center()));
        self.doc
            .camera
            .orbit_around(delta * self.general_settings.mouse_orbit_speed(), center);
    }

    fn update_compass_orbit(&mut self, ctx: &egui::Context, gesture: &mut Gesture, pos: Pos2) {
        let GestureKind::Compass { pivot, dragged, .. } = &mut gesture.kind else {
            return;
        };
        if !matches!(
            gesture.button,
            egui::PointerButton::Primary | egui::PointerButton::Middle
        ) {
            return;
        }
        if !*dragged && gesture.start.distance(pos) < 5. {
            return;
        }
        let delta = if *dragged {
            pos - gesture.last
        } else {
            pos - gesture.start
        };
        *dragged = true;
        if delta != Vec2::ZERO {
            if self
                .general_settings
                .navigation_pans(Some(gesture.button), ctx.input(|i| i.modifiers.shift))
            {
                // Share Orbit's pan speed, viewport scale, and pivot reset.
                // Read Shift on every movement so it can change mid-drag.
                self.navigate(ctx, dv(delta), pivot, Some(gesture.button));
            } else {
                let center = self
                    .stage_orbit_center()
                    .unwrap_or_else(|| *pivot.get_or_insert_with(|| self.orbit_center()));
                // Keep the compass's own sensitivity, while honoring orbit inversion.
                let direction = if self.general_settings.invert_orbit {
                    -1.
                } else {
                    1.
                };
                self.doc.camera.orbit_around(dv(delta) * direction, center);
                self.camera_changed(ctx);
            }
            ctx.request_repaint();
        }
    }

    /// The nearest visible surface point under `pos`, if any.
    fn surface_under(&mut self, pos: Pos2) -> Option<DVec3> {
        let point = dv(pos - self.viewport.min);
        let size = dv(self.viewport.size());
        let ray = self.doc.camera.ray(point, size);
        self.zoom_surface(ray)
    }

    fn zoom_surface(&mut self, ray: benchup_core::Ray) -> Option<DVec3> {
        if self.main_section == MainSection::Assembly {
            return self.assembly.hit(ray).map(|(_, point)| point);
        }
        if let Some(pose) = self.rendered_joint_pose() {
            return self.render_picking_cache
                .joint_hit(
                    &self.render_face_cache,
                    &self.render_entity_cache,
                    ray,
                    pose,
                )
                .map(|(_, point)| point);
        }
        let (faces, entities, picking) = if self.checking_design()
            && self.checks.inspection_model().is_some()
        {
            (&self.render_face_cache, &self.render_entity_cache, &self.render_picking_cache)
        } else if self.design_exploded()
            && self.prepare_exploded_picking().is_some()
        {
            (
                &self.render_face_cache,
                &self.render_entity_cache,
                &self.render_picking_cache,
            )
        } else if !self.doc.model.has_machining()
            && self.doc.model.connections.is_empty()
        {
            self.prepare_picking();
            (&self.face_cache, &self.entity_cache, &self.picking_cache)
        } else {
            let scope = self.main_section.joinery_scope(&self.doc.model);
            let (_, faces, entities, picking) =
                self.joinery_geometry
                    .evaluated_picking(&self.doc.model, scope, &self.doc.display);
            (faces, entities, &*picking)
        };
        // Context geometry is faded/hidden while editing another group. It
        // must not slow zooming toward the active geometry behind it. The scoped
        // query also excludes inherited object, geometry and tag visibility.
        picking.nearest(faces, entities, ray, false).map(|(_, _, hit)| hit)
    }

    pub(super) fn zoom_camera_at(&mut self, scroll: f64, pos: Pos2) {
        let point = dv(pos - self.viewport.min);
        let size = dv(self.viewport.size());
        let surface = self.surface_under(pos);
        self.doc.camera.zoom_to_surface(
            scroll * self.general_settings.mouse_zoom_speed(),
            point,
            size,
            surface,
        );
    }

    fn zoom_viewport(&mut self, ctx: &egui::Context) -> Option<Pos2> {
        let scroll = self.viewport_wheel_scroll(ctx);
        if scroll.abs() <= 0.01 {
            return None;
        }
        let pos = ctx.input(|i| i.pointer.hover_pos())?;
        self.zoom_camera_at(scroll as f64, pos);
        self.camera_changed(ctx);
        Some(pos)
    }

    /// Process canvas input and report whether to draw the live snap marker.
    fn viewport_input(&mut self, ctx: &egui::Context, response: &egui::Response) -> bool {
        // Whatever ended the gesture also let go of the pin.
        if !self.gesture.as_ref().is_some_and(|g| matches!(g.kind, GestureKind::LathPin)) {
            self.lath_drag = None;
        }
        if self.tool == Tool::Walk {
            self.walk_viewport_input(ctx, response);
            return false;
        }
        if self.fastener_handle_under_pointer(ctx, response.rect) {
            return false;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.updates.open {
            return false;
        }

        if self.project.blocked() || self.screenshot.open || self.profile_dialog.is_some() {
            return false;
        }
        if self.settings_open
            || self.help
            || self.about
            || self.release_notes.open
            || self.object_creation.is_some()
            || self.knekt_draft.is_some()
            || self.object_rename.is_some()
            || self.text_editor.is_some()
        {
            self.drawing_orbit_down = false;
            self.drawing_orbit_pivot = None;
            self.viewport_pointer = None;
            if self.tool == Tool::Freehand {
                self.drawing = None;
            }
            self.gesture = None;
            self.section_drag = None;
            if self.tool == Tool::GrainDirection {
                self.snap = None;
            }
            return false;
        }
        let events = ctx.input(|i| i.events.clone());
        let focused = ctx.input(|i| i.focused);
        if !focused {
            self.orbit_key_down = false;
            self.drawing_orbit_down = false;
            self.drawing_orbit_pivot = None;
            self.viewport_pointer = None;
            if self.tool == Tool::Freehand {
                self.drawing = None;
            }
            self.gesture = None;
            self.section_drag = None;
            self.hover = None;
            if self.tool == Tool::GrainDirection {
                self.snap = None;
            }
            return false;
        }
        if response.enabled() && self.joint_marker_under_pointer(ctx, response.rect) {
            self.zoom_viewport(ctx);
            return false;
        }
        let mut refresh_pointer = !events
            .iter()
            .any(|event| matches!(event, egui::Event::PointerMoved(_)));
        // Native mouse input interleaves absolute positions and raw deltas.
        // We do not use raw deltas; discard them before looking ahead so they
        // cannot turn one pending pointer position into hundreds of snap queries.
        // Match the accepted key events themselves: UI controls may consume
        // other events between keyboard handling and viewport replay.
        let mut navigation_key_transitions = std::mem::take(&mut self.navigation_key_transitions);
        let mut events = events
            .into_iter()
            .filter(|event| !matches!(event, egui::Event::MouseMoved(_)))
            .peekable();
        while let Some(event) = events.next() {
            if let egui::Event::Key {
                key: key @ (Key::V | Key::Space),
                pressed,
                modifiers,
                ..
            } = &event
                && let Some(index) = navigation_key_transitions
                    .iter()
                    .position(|key_event| key_event == &event)
            {
                navigation_key_transitions.drain(..=index);
                if *key == Key::Space {
                    self.pan_key_down = *pressed;
                    refresh_pointer = true;
                    continue;
                }
                let was_down = self.orbit_key_down;
                self.orbit_key_down = *pressed;
                if *pressed {
                    self.orbit_key_moved = false;
                } else if was_down && !self.orbit_key_moved {
                    self.tap_navigation_key(Key::V, ctx);
                }
                refresh_pointer = true;
                self.update_drawing_orbit(*modifiers);
                continue;
            }
            // Keep every stroke sample, but coalesce consecutive hover/navigation
            // positions. Button and keyboard events remain ordered barriers.
            let stroking = self.gesture.as_ref().is_some_and(|gesture| {
                matches!(
                    gesture.kind,
                    GestureKind::Freehand { .. } | GestureKind::Erase { .. }
                )
            });
            if matches!(event, egui::Event::PointerMoved(_))
                && matches!(events.peek(), Some(egui::Event::PointerMoved(_)))
                && !stroking
            {
                continue;
            }
            if self.section_plane_event(ctx, &event, response) {
                refresh_pointer = false;
                continue;
            }
            match event {
                egui::Event::MouseWheel {
                    modifiers,
                    source: egui::MouseWheelSource::Wheel | egui::MouseWheelSource::Unknown,
                    phase: egui::TouchPhase::Move,
                    delta,
                    ..
                } if modifiers.ctrl && self.drilling() && response.hovered()
                    && delta.y.is_finite() && delta.y != 0. =>
                {
                    let size = benchup_core::router::Settings::SIZE;
                    let mm = self.router.diameter * 1000. + f64::from(delta.y.signum());
                    self.router.diameter = (mm / 1000.).clamp(*size.start(), *size.end());
                    ctx.request_repaint();
                }
                egui::Event::ModifiersChanged(modifiers) => {
                    refresh_pointer |=
                        self.drawing_orbit_down && !self.hover_orbit_active(modifiers);
                    self.update_drawing_orbit(modifiers);
                }
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed: true,
                    modifiers,
                } if response.contains_pointer() && self.viewport.contains(pos) => {
                    if button == egui::PointerButton::Primary
                        && !self.orbit_key_down
                        && self.constraint_badge_at(pos)
                    {
                        // The badge owns this click, including when there is a face behind it.
                        continue;
                    }
                    if button != egui::PointerButton::Primary || self.compass_contains(pos) {
                        self.selection_click = None;
                    }
                    if self.compass_contains(pos) {
                        if self.gesture.is_none() {
                            self.gesture = Some(Gesture {
                                button,
                                start: pos,
                                last: pos,
                                kind: GestureKind::Compass {
                                    pivot: None,
                                    dragged: false,
                                },
                            });
                            self.hover = None;
                            self.flip_hover = None;
                            self.viewport_pointer = None;
                        }
                        continue;
                    }
                    if self.tool == Tool::Orbit && self.setting_orbit_focus && !self.pan_key_down {
                        if button == egui::PointerButton::Primary {
                            self.prepare_picking();
                            if let Some(snap) = self.infer_snap(pos, None, None, false) {
                                self.doc.orbit_focus = Some(snap.point);
                                self.orbit_origin = sidebar::OrbitOrigin::Focused;
                                self.setting_orbit_focus = false;
                                self.camera_changed(ctx);
                            }
                            continue;
                        }
                        if button == egui::PointerButton::Secondary {
                            self.setting_orbit_focus = false;
                            continue;
                        }
                    }
                    self.update_drawing_orbit(modifiers);
                    if button == egui::PointerButton::Secondary {
                        if self.pending_relation.is_some() {
                            continue;
                        }
                        self.solid_first = None;
                        self.flip_hover = None;
                        self.measurement = None;
                        self.drawing = None;
                        self.gesture = None;
                        self.paste_preview = None;
                        self.modeling = None;
                        self.last_move_copy = None;
                        self.length_input.clear();
                        self.context_position =
                            (self.main_section != MainSection::Joinery).then_some(pos);
                        if self.main_section == MainSection::Shaping {
                            continue;
                        }
                        let hit = self.pick_viewport_hit(
                            dv(pos - self.viewport.min),
                            dv(self.viewport.size()),
                            true,
                        ).filter(|&hit| !self.protected_machining_hit(hit));
                        self.context_face = hit.and_then(|hit| self.svg_context_face(pos, hit));
                        self.picked_part_primitive = None;
                        self.constraint_point = None;
                        let hit = hit.map(|h| h.target);
                        if self.main_section != MainSection::Joinery
                            || hit.is_some()
                            || self.joinery_edit_members().is_none()
                        {
                            self.select_context_target(hit);
                        }
                        continue;
                    }
                    if self.gesture.is_some() {
                        continue;
                    }
                    let kind = if self.pan_key_down && button == egui::PointerButton::Primary {
                        self.selection_click = None;
                        self.hover = None;
                        self.flip_hover = None;
                        GestureKind::Pan
                    } else if button == egui::PointerButton::Middle
                        || (button == egui::PointerButton::Primary && self.tool == Tool::Orbit)
                    {
                        self.hover = None;
                        self.flip_hover = None;
                        self.drawing_orbit_pivot = None;
                        GestureKind::Navigate { pivot: None }
                    } else if button == egui::PointerButton::Primary {
                        if self.drawing_orbit_down {
                            GestureKind::DrawingNavigate
                        } else if self.paste_preview.is_some() {
                            GestureKind::Paste
                        } else {
                            match self.tool {
                                Tool::Select => GestureKind::Select {
                                    additive: modifiers.shift,
                                },
                                Tool::Lath => if self.grab_lath(pos) { GestureKind::LathPin } else { GestureKind::Measure },
                                Tool::TapeMeasure
                                | Tool::Protractor
                                | Tool::Chain
                                | Tool::Square
                                | Tool::Compass
                                | Tool::Dimensions
                                | Tool::Text => GestureKind::Measure,
                                Tool::GrainDirection => GestureKind::GrainDirection,
                                Tool::WoodGlue => GestureKind::WoodGlue,
                                Tool::Router => GestureKind::Router,
                                Tool::Clean => GestureKind::Clean,
                                Tool::Flip
                                | Tool::OuterShell
                                | Tool::Union
                                | Tool::Intersect
                                | Tool::Trim
                                | Tool::Split => GestureKind::Solid,
                                Tool::Line => GestureKind::Line,
                                Tool::Image => {
                                    let started = self.drawing.is_none();
                                    if started {
                                        self.begin_drawing(pos);
                                    }
                                    GestureKind::Image { started }
                                }
                                Tool::Rectangle
                                | Tool::Sketch
                                | Tool::Circle
                                | Tool::Polygon
                                | Tool::Arc => GestureKind::Shape,
                                Tool::Freehand => {
                                    self.begin_drawing(pos);
                                    GestureKind::Freehand { paused: false }
                                }
                                Tool::PushPull
                                | Tool::Scale
                                | Tool::Offset
                                | Tool::Move
                                | Tool::Rotate
                                | Tool::Paint => GestureKind::Modeling,
                                Tool::Erase => GestureKind::Erase {
                                    ids: self.sweep_erase(pos, pos),
                                },
                                Tool::Orbit | Tool::Walk => unreachable!(),
                            }
                        }
                    } else {
                        continue;
                    };
                    self.gesture = Some(Gesture {
                        button,
                        start: pos,
                        last: pos,
                        kind,
                    });
                    ctx.memory_mut(|m| {
                        if let Some(id) = m.focused() {
                            m.surrender_focus(id);
                        }
                    });
                }
                egui::Event::PointerMoved(pos) => {
                    let compass_drag = self
                        .gesture
                        .as_ref()
                        .is_some_and(|gesture| matches!(gesture.kind, GestureKind::Compass { .. }));
                    let in_viewport =
                        self.viewport.contains(pos) && !self.compass_contains(pos) && !compass_drag;
                    let over_canvas = in_viewport && response.contains_pointer();
                    let over_selection_toolbar = in_viewport
                        && !over_canvas
                        && response.enabled()
                        && ctx.layer_id_at(pos) == Some(selection_toolbar::layer_id());
                    let mouse_navigation = self.gesture.as_ref().is_some_and(|gesture| {
                        matches!(
                            gesture.kind,
                            GestureKind::Navigate { .. }
                                | GestureKind::Pan
                                | GestureKind::Compass { .. }
                        )
                    });
                    // Modifier navigation follows hover motion as well as drags.
                    // Use the last processed position, not egui's final position
                    // for this frame, so the first movement after key-down counts.
                    if self.drawing_orbit_down
                        && (over_canvas || (self.orbit_key_down && over_selection_toolbar))
                        && !mouse_navigation
                    {
                        if let Some(previous) = self.viewport_pointer {
                            let mut pivot = self.drawing_orbit_pivot;
                            self.navigate(ctx, dv(pos - previous), &mut pivot, None);
                            self.drawing_orbit_pivot = pivot;
                            self.orbit_key_moved |= self.orbit_key_down && pos != previous;
                        }
                    }
                    // Keep the motion baseline even if V is pressed over the toolbar.
                    self.viewport_pointer = (over_canvas || over_selection_toolbar).then_some(pos);
                    if let Some(mut gesture) = self.gesture.take() {
                        self.update_compass_orbit(ctx, &mut gesture, pos);
                        match &mut gesture.kind {
                            GestureKind::Navigate { pivot } => {
                                self.navigate(
                                    ctx,
                                    dv(pos - gesture.last),
                                    pivot,
                                    Some(gesture.button),
                                );
                            }
                            GestureKind::Pan => {
                                self.pan_viewport(dv(pos - gesture.last));
                                self.camera_changed(ctx);
                            }
                            GestureKind::Erase { ids } => {
                                ids.extend(self.sweep_erase(gesture.last, pos));
                            }
                            GestureKind::Freehand { paused } if !self.drawing_orbit_down => {
                                if !*paused || pos != gesture.last {
                                    *paused = false;
                                    self.sample_freehand(pos);
                                }
                            }
                            _ => {}
                        }
                        gesture.last = pos;
                        self.gesture = Some(gesture);
                    }
                    if over_canvas {
                        self.update_pointer(pos);
                    } else {
                        self.hover = None;
                        self.flip_hover = None;
                    }
                }
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed: false,
                    modifiers,
                } => {
                    self.update_drawing_orbit(modifiers);
                    if self.gesture.as_ref().is_some_and(|g| g.button == button) {
                        let mut gesture = self.gesture.take().unwrap();
                        self.update_compass_orbit(ctx, &mut gesture, pos);
                        match gesture.kind {
                            GestureKind::Compass { .. }
                            | GestureKind::Navigate { .. }
                            | GestureKind::Pan
                            | GestureKind::DrawingNavigate => {}
                            GestureKind::Select { additive } => {
                                let dragged = gesture.start.distance(pos) > 4.;
                                if self.pending_relation.is_some() {
                                    if !dragged && self.viewport.contains(pos) {
                                        self.pick_relation_edge(ctx, pos);
                                    }
                                    return false;
                                }
                                self.picked_part_primitive = None;
                                self.constraint_point = None;
                                let mut hits = if dragged {
                                    let revision = self.document_revision(ctx);
                                    self.entity_cache
                                        .update_for_revision(&self.doc.model, revision);
                                    selection::box_select_with_state(
                                        &self.doc.model,
                                        &self.doc.camera,
                                        dv(self.viewport.size()),
                                        dv(gesture.start - self.viewport.min),
                                        dv(pos - self.viewport.min),
                                        self.doc.display.guides,
                                        |id| {
                                            let state = self.entity_cache.get(id);
                                            (state.hidden, state.context)
                                        },
                                    )
                                } else {
                                    let hit = self.pick_viewport_hit(
                                        dv(pos - self.viewport.min),
                                        dv(self.viewport.size()),
                                        true,
                                    );
                                    if hit.is_some_and(|hit| self.protected_machining_hit(hit)) {
                                        // A feature hit leaves the current edit context open.
                                        self.selection_click = None;
                                        continue;
                                    }
                                    hit.into_iter().map(|hit| hit.target).collect()
                                };
                                if dragged && self.main_section == MainSection::Design {
                                    let revision = self.document_revision(ctx);
                                    self.shaping_lists.update_drills(&self.doc.model, revision);
                                    hits.retain(|&id| !self.design_machining_geometry(id));
                                }
                                if !self.doc.display.guides {
                                    hits.retain(|id| !self.doc.model.guides.contains_key(id));
                                }
                                if !dragged && self.viewport.contains(pos) {
                                    if self.select_click(
                                        ctx,
                                        pos,
                                        hits.first().copied(),
                                        additive || modifiers.shift,
                                    ) {
                                        return false;
                                    }
                                } else if additive || modifiers.shift {
                                    self.selection_click = None;
                                    for id in hits {
                                        if !self.selected.remove(&id) {
                                            self.selected.insert(id);
                                        }
                                    }
                                } else {
                                    self.selection_click = None;
                                    self.selected = hits;
                                }
                            }
                            GestureKind::Paste
                                if self.viewport.contains(pos)
                                    && gesture.start.distance(pos) < 5. =>
                            {
                                self.update_pointer(pos);
                                if let Some(preview) = self.paste_preview.take() {
                                    self.paste_at(
                                        ctx,
                                        &preview.clipboard,
                                        preview.point - preview.clipboard.anchor,
                                    );
                                    self.snap = None;
                                }
                            }
                            GestureKind::Solid
                                if self.viewport.contains(pos)
                                    && gesture.start.distance(pos) < 5. =>
                            {
                                self.solid_click(pos, ctx);
                            }
                            GestureKind::LathPin => self.drop_lath_pin(pos, ctx),
                            GestureKind::Measure
                                if self.viewport.contains(pos)
                                    && gesture.start.distance(pos) < 5. =>
                            {
                                self.measurement_click(pos, ctx);
                            }
                            GestureKind::Router
                                if self.viewport.contains(pos)
                                    && gesture.start.distance(pos) < 5. =>
                            {
                                if self.drilling() {
                                    self.drill_click(pos, ctx);
                                } else {
                                    self.router_click(pos, ctx);
                                }
                            }
                            GestureKind::Clean
                                if self.viewport.contains(pos)
                                    && gesture.start.distance(pos) < 5. =>
                            {
                                self.clean_shaping_click(pos, ctx);
                            }
                            GestureKind::WoodGlue
                                if self.viewport.contains(pos)
                                    && gesture.start.distance(pos) < 5. =>
                            {
                                self.wood_glue_click(pos, ctx);
                            }
                            GestureKind::GrainDirection
                                if self.viewport.contains(pos)
                                    && gesture.start.distance(pos) < 5. =>
                            {
                                if let Some(index) = self.material_grain_preset() {
                                    self.apply_grain_brush(pos, index, modifiers.shift, ctx);
                                } else {
                                    self.grain_click(pos, ctx);
                                }
                            }
                            GestureKind::Line
                                if self.viewport.contains(pos)
                                    && gesture.start.distance(pos) < 5. =>
                            {
                                self.update_pointer(pos);
                                if self.line_start.is_some() {
                                    self.commit_line(ctx, !self.length_input.is_empty());
                                } else if let Some(snap) = self.snap {
                                    self.line_start = Some(snap.point);
                                    self.update_pointer(pos);
                                }
                            }
                            GestureKind::Image { started } if self.viewport.contains(pos) => {
                                self.update_pointer(pos);
                                if !started || gesture.start.distance(pos) >= 5. {
                                    self.commit_drawing(ctx);
                                }
                            }
                            GestureKind::Shape
                                if self.viewport.contains(pos)
                                    && gesture.start.distance(pos) < 5. =>
                            {
                                if self.drawing.is_some() {
                                    self.commit_drawing_at(ctx, Some(pos));
                                } else {
                                    self.begin_drawing(pos);
                                }
                            }
                            GestureKind::Freehand { paused } => {
                                if !paused && self.viewport.contains(pos) {
                                    self.update_pointer(pos);
                                } else {
                                    self.snap =
                                        self.drawing.as_ref().and_then(|d| d.points.last()).map(
                                            |&point| Snap {
                                                point,
                                                kind: Inference::Plane,
                                            },
                                        );
                                }
                                self.commit_drawing(ctx);
                            }
                            GestureKind::Erase { mut ids } => {
                                ids.extend(self.sweep_erase(gesture.last, pos));
                                let before = self.doc.model.clone();
                                self.doc.model.erase(&ids);
                                self.finish_edit(tr!("app.erase_geometry"), before, ctx);
                            }
                            GestureKind::Modeling
                                if self.viewport.contains(pos)
                                    && gesture.start.distance(pos) < 5. =>
                            {
                                if self.modeling.is_some() {
                                    self.update_modeling(pos);
                                    self.commit_modeling(ctx);
                                } else {
                                    self.begin_modeling(pos, ctx);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                egui::Event::PointerGone => {
                    self.drawing_reference = None;
                    self.drawing_guide = None;
                    self.drawing_axis_guides.clear();
                    self.drawing_projection = None;
                    self.viewport_pointer = None;
                    self.drawing_orbit_pivot = None;
                    if self.tool == Tool::Freehand {
                        self.drawing = None;
                    }
                    self.gesture = None;
                    self.hover = None;
                }
                _ => {}
            }
        }
        // Reconcile missing releases only after replaying the frame: a complete
        // press/move/release sequence can legitimately end with V already up.
        if self.orbit_key_down && !ctx.input(|i| i.key_down(Key::V)) {
            self.orbit_key_down = false;
        }
        self.pan_key_down = self.pan_key.is_some();
        self.update_drawing_orbit(ctx.input(|i| i.modifiers));
        // Menus and other overlays can cover the viewport without pointer motion.
        let over_compass = ctx
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|pos| self.compass_contains(pos));
        let compass_drag = self
            .gesture
            .as_ref()
            .is_some_and(|gesture| matches!(gesture.kind, GestureKind::Compass { .. }));
        let over_section = self.section_drag.is_some()
            || ctx
                .input(|i| i.pointer.hover_pos())
                .is_some_and(|pos| self.section_handle_at(pos));
        let over_canvas =
            response.contains_pointer() && !over_compass && !compass_drag && !over_section;
        if !over_canvas {
            self.hover = None;
            self.flip_hover = None;
            if self.tool == Tool::GrainDirection {
                self.snap = None;
            }
        } else if response.hovered() && refresh_pointer {
            if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                self.update_pointer(pos);
            }
        }
        if response.hovered() && !over_compass && !compass_drag && !over_section {
            if let Some(pos) = self.zoom_viewport(ctx) {
                self.update_pointer(pos);
            }
        }
        // Keep the last snap for the drawing preview and keyboard input.
        over_canvas && response.hovered()
    }

    fn paint_tool_cursor(&self, ctx: &egui::Context, response: &egui::Response) {
        if self.orbit_key_down && self.drawing_orbit_down {
            return;
        }
        if self.panning() {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            return;
        }
        if self.tool == Tool::Walk && self.walk.person.is_some() {
            if response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            return;
        }
        if response.enabled() && self.joint_marker_under_pointer(ctx, response.rect) {
            ctx.set_cursor_icon(egui::CursorIcon::Default);
            return;
        }
        if !response.enabled() || !response.hovered() || !response.contains_pointer() {
            return;
        }
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        if self.section_drag.is_some() || self.section_handle_at(pos) {
            return;
        }
        if self.compass_contains(pos)
            || self
                .gesture
                .as_ref()
                .is_some_and(|gesture| matches!(gesture.kind, GestureKind::Compass { .. }))
        {
            return;
        }
        if self.pan_key_down {
            ctx.set_cursor_icon(egui::CursorIcon::Grab);
            return;
        }
        if self.tool == Tool::Orbit && self.setting_orbit_focus && !self.navigating() {
            #[cfg(target_arch = "wasm32")]
            if crate::tool_cursor::show_focus(ctx) {
                ctx.set_cursor_icon(egui::CursorIcon::None);
                return;
            }
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                egui::Id::unique("viewport_tool_cursor"),
            ));
            ctx.set_cursor_icon(egui::CursorIcon::None);
            icons::origin_target(
                &painter,
                pos,
                if ctx.global_style().visuals.dark_mode {
                    Color32::WHITE
                } else {
                    Color32::BLACK
                },
            );
            return;
        }
        let tool = if self.navigating() {
            Tool::Orbit
        } else {
            match self.tool {
                Tool::Rectangle | Tool::Sketch | Tool::Circle | Tool::Polygon | Tool::Arc => {
                    Tool::Line
                }
                tool => tool,
            }
        };
        if tool == Tool::Move && self.main_section == MainSection::Assembly {
            // Position replaces the system pointer directly over the hardware.
            if self.assembly.position_target.is_some() {
                Self::paint_cursor_icon(ctx, icons::CursorGlyph::Tool(tool), pos, Vec2::ZERO, Vec2::ZERO);
            } else {
                ctx.set_cursor_icon(egui::CursorIcon::Default);
            }
            return;
        }
        if tool == Tool::Select {
            if self.main_section == MainSection::Assembly && self.assembly.interact_cursor(response) {
                // Place the hit point at the fingertip (9.5, 4.5 on the 24-unit icon).
                let hotspot = egui::vec2(-2.5, -7.5) * (28. / 24.);
                Self::paint_cursor_icon(ctx, icons::CursorGlyph::Interact, pos, hotspot, Vec2::ZERO);
                return;
            }
            ctx.set_cursor_icon(if self.pending_relation.is_some() {
                egui::CursorIcon::Crosshair
            } else {
                egui::CursorIcon::Default
            });
            return;
        }
        let size = 28.;
        // Keep the pencil point at the actual interaction position.
        // Symmetric tool icons use their center as the hotspot.
        let hotspot = match tool {
            Tool::Line => egui::vec2(-0.95, 0.95),
            _ => Vec2::ZERO,
        } * (size * 0.36);
        // Keep tool icons clear of the action point, even for exact snaps.
        let measurement_tool = tool.is_measuring() || tool == Tool::Image;
        let offset = if measurement_tool
            || matches!(
                tool,
                Tool::Move | Tool::Rotate | Tool::Scale | Tool::PushPull | Tool::Offset
            ) {
            egui::vec2(15., 15.)
        } else {
            Vec2::ZERO
        };
        if measurement_tool && self.gpu_ready && self.history_preview.is_none() {
            let painter = ctx
                .layer_painter(response.layer_id)
                .with_clip_rect(response.rect);
            let snap = self.snap.and_then(|snap| {
                self.doc
                    .camera
                    .project(snap.point, dv(response.rect.size()))
                    .map(|point| (response.rect.min + pv(point), snap.kind))
            });
            if let Some((point, kind)) = snap {
                // Text and Image already share the drawing inference overlay.
                if tool.is_measuring() && tool != Tool::Text {
                    measurement_tools::paint_anchor(&painter, point, kind);
                }
            } else {
                // Screen-space feedback remains available when there is no
                // world target to project, including free dimension placement.
                let color = Palette::for_painter(&painter).muted;
                painter.circle_stroke(pos, 4., Stroke::new(1.5, color));
            }
        }
        Self::paint_cursor_icon(ctx, icons::CursorGlyph::Tool(tool), pos, hotspot, offset);
    }

    fn paint_cursor_icon(ctx: &egui::Context, glyph: icons::CursorGlyph, pos: Pos2, hotspot: Vec2, offset: Vec2) {
        #[cfg(target_arch = "wasm32")]
        if crate::tool_cursor::show(ctx, glyph, hotspot, offset) {
            ctx.set_cursor_icon(egui::CursorIcon::None);
            return;
        }
        // Let the tool cursor overlap adjacent panels at viewport edges.
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::unique("viewport_tool_cursor"),
        ));
        ctx.set_cursor_icon(egui::CursorIcon::None);
        let rect = Rect::from_center_size(pos - hotspot + offset, Vec2::splat(28.));
        match glyph {
            icons::CursorGlyph::Tool(tool) => icons::tool(&painter, rect, tool),
            icons::CursorGlyph::Interact => icons::interact_cursor(&painter, rect),
        }
    }

    #[cfg(test)]
    fn paint_scene(&mut self, ui: &egui::Ui, rect: Rect) {
        self.paint_scene_with_background(ui, rect, true, true, None);
    }

    fn uses_evaluated_scene(&self) -> bool {
        self.design_exploded()
            || (self.checking_design() && self.checks.exploded_model().is_some())
            || self.relationship_preview().is_some()
            || self.history_preview.is_some()
            || (self.tool == Tool::Orbit && self.joinery_edit_members().is_some())
            || self
                .modeling
                .as_ref()
                .is_some_and(|edit| edit.preview.is_some())
            || !self.doc.model.connections.is_empty()
            || !self.doc.model.routes.is_empty()
            || self.joint_highlight_preview_key().is_some()
    }

    fn paint_scene_with_background(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        background: bool,
        show_live_snap: bool,
        axis_lock_bar: Option<Rect>,
    ) {
        self.scene_cache.explosion = None;
        self.scene_cache.joint_pose = None;
        self.scene_cache.detail_pose = None;
        let evaluated = self.uses_evaluated_scene();
        // Prepare picking while the scene is being prepared, not on its first
        // click. Plain source and render geometry can start from the same data.
        if background
            && !self.design_exploded()
            && self.doc.model.faces.len() >= 1024
            && self.face_cache.revision() == 0
            && self.doc.model.connections.is_empty()
            && self.doc.model.routes.is_empty()
        {
            self.prepare_picking();
            self.picking_cache.prepare_view(
                &self.doc.model,
                &self.face_cache,
                &self.doc.camera,
                dv(rect.size()),
            );
            if evaluated {
                self.render_face_cache = self.face_cache.clone();
                self.render_entity_cache = self.entity_cache.clone();
            }
        }
        if !evaluated {
            self.paint_evaluated_scene(ui, rect, background, show_live_snap, axis_lock_bar);
            return;
        }
        // All scene helpers see the same evaluated geometry while painting.
        // Restore source caches before handling input/inspector queries again.
        std::mem::swap(&mut self.face_cache, &mut self.render_face_cache);
        std::mem::swap(&mut self.entity_cache, &mut self.render_entity_cache);
        std::mem::swap(&mut self.picking_cache, &mut self.render_picking_cache);
        self.paint_evaluated_scene(ui, rect, background, show_live_snap, axis_lock_bar);
        std::mem::swap(&mut self.face_cache, &mut self.render_face_cache);
        std::mem::swap(&mut self.entity_cache, &mut self.render_entity_cache);
        std::mem::swap(&mut self.picking_cache, &mut self.render_picking_cache);
    }

    fn add_drawing_preview(&self, mesh: &mut renderer::Mesh, camera: &Camera, ui: &egui::Ui) {
        let colors = Palette::for_model(ui);
        if matches!(self.tool, Tool::Router | Tool::Clean)
            && self.history_preview.is_none()
            && let Some(edge) = self.hover.and_then(|id| self.doc.model.edges.get(&id))
        {
            let (a, b) = self.doc.model.points(edge);
            if let Some((a, b)) = self.doc.display.section_segment(a, b) {
                // Keep the full hover stroke visible along rear silhouettes.
                mesh.overlay_line(a, b, 4., colors.accent, false);
            }
        }
        if let (Some(start), Some(snap)) = (self.trace_start(), self.line_preview_snap()) {
            let color = self
                .preview_alignment()
                .or_else(|| self.active_drawing_guide().map(|g| g.axis))
                .map(|axis| self.axis_color(axis))
                .unwrap_or(colors.ink);
            mesh.world_line(camera, start, snap.point, 2.2, color);
        }
        if self.tool == Tool::Image
            && self.images.preferences.offset != DVec3::ZERO
            && let Some(drawing) = &self.drawing
        {
            mesh.world_line(
                camera,
                drawing.origin,
                drawing.origin + self.images.preferences.offset,
                1.2,
                ACCENT,
            );
        }
        if self.tool == Tool::Sketch {
            self.add_sketch_preview(mesh);
            return;
        }
        for pair in self.drawing_points().windows(2) {
            mesh.world_line(
                camera,
                pair[0],
                pair[1],
                2.2,
                self.lock
                    .map(|axis| self.axis_color(axis))
                    .unwrap_or(ACCENT),
            );
        }
    }

    fn paint_evaluated_scene(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        background: bool,
        show_live_snap: bool,
        axis_lock_bar: Option<Rect>,
    ) {
        #[cfg(not(target_arch = "wasm32"))]
        let _profile = viewport_benchmark::scope("scene");
        self.refresh_scale_cage(ui.ctx());
        self.scene_cache.scale_transform = self
            .modeling
            .as_ref()
            .filter(|_| self.tool == Tool::Scale && self.history_preview.is_none())
            .and_then(|edit| {
                edit.gpu_scale.map(|factors| renderer::ScaleTransform {
                    pivot: edit.center,
                    factors,
                })
            });
        let colors = Palette::for_ui(ui);
        let model_colors = Palette::for_model(ui);
        let faces = FacePalette::for_ui(ui);
        let preview = self.relationship_preview().cloned();
        let committed = preview.is_none() && self.history_preview.is_none()
            && self
                .modeling
                .as_ref()
                .is_none_or(|edit| edit.preview.is_none());
        let source_revision = (committed
            && self.doc.model.connections.is_empty()
            && self.doc.model.routes.is_empty())
        .then(|| self.document_revision(ui.ctx()));
        let machining_revision = (committed
            && (!self.doc.model.connections.is_empty() || !self.doc.model.routes.is_empty()))
        .then(|| self.document_revision(ui.ctx()));
        let exploded = if self.checking_design() {
            self.checks.explosion_frame(&self.doc.display, &mut self.scene_cache)
        } else {
            self.design_exploded().then(|| self.inspection_render_model()).flatten()
        };
        // History previews affect rendering only; editing, saving and picking
        // continue to use the committed document.
        let model = self.history_preview.as_ref().or(preview.as_deref()).unwrap_or_else(|| {
            self.modeling
                .as_ref()
                .and_then(|edit| edit.preview.as_ref())
                .unwrap_or(&self.doc.model)
        });
        let source_stock = model;
        let joinery_scope = self.main_section.joinery_scope(model);
        // Inspection already captured the evaluated assembly independently of
        // the editing scope entered when selecting a nested board.
        let evaluated = exploded.is_none()
            && (!model.connections.is_empty() || !model.routes.is_empty());
        if evaluated {
            #[cfg(not(target_arch = "wasm32"))]
            let _profile = viewport_benchmark::scope("geometry_update");
            self.joinery_geometry.update_render(
                model,
                joinery_scope,
                self.history_preview.is_none()
                    && self
                        .modeling
                        .as_ref()
                        .is_some_and(|edit| edit.preview.is_some()),
                ui.ctx(),
                &self.doc.display,
                &self.shadow_cache,
                machining_revision,
            );
        } else if exploded.is_none() {
            self.joinery_geometry.clear_removed_connections();
        }
        let joint_preview = self.joint_highlight_preview_key();
        let prepared_shadows = self
            .joinery_geometry
            .prepared_shadows
            .take()
            .filter(|_| joint_preview.is_none() && evaluated);
        let model = joint_preview
            .as_ref()
            .and_then(|_| self.joinery_dialog.preview_model())
            .unwrap_or_else(|| {
                if !evaluated {
                    model
                } else {
                    &self.joinery_geometry.result.as_ref().unwrap().model
                }
            });
        let detail = (self.main_section == MainSection::Joinery
            && self.tool == Tool::Orbit
            && committed)
            .then(|| self.joinery_edit_members())
            .flatten()
            .and_then(|members| {
                let stock = joint_preview
                    .as_ref()
                    .and_then(|_| self.joinery_dialog.preview_stock())
                    .unwrap_or(&self.doc.model);
                let connectors = joint_preview
                    .as_ref()
                    .map(|(_, settings)| settings)
                    .or_else(|| self.saved_connector_settings(members));
                joinery::detail_view(
                    ui.ctx(),
                    model,
                    stock,
                    members,
                    connectors
                        .map_or_else(|| self.joinery_depth_axis(), |settings| settings.depth_axis),
                    machining_revision.or(source_revision)?,
                    self.active_joint_preview(),
                    connectors,
                )
            });
        // Solid detail uses the resident renderer's per-owner vertex translation.
        // Translucent faces and section cuts need the precision renderer's depth ordering.
        let display = &self.doc.display;
        let solid_detail = detail.is_some()
            && !display.x_ray
            && !display.section_cuts
            && !display.section_planes
            && !display.back_edges
            && !display.fog
            && (!display.hidden_geometry || model.hidden.is_empty())
            && matches!(
                display.face_style,
                benchup_core::FaceStyle::Shaded | benchup_core::FaceStyle::Materials
            );
        self.scene_cache.detail_pose = detail
            .as_ref()
            .map(|d| (d.stock, d.pose(self.joinery_dialog.separation)));
        self.scene_cache.joint_pose = detail.as_ref().map(|detail| {
            detail.pose(if solid_detail {
                self.joinery_dialog.separation
            } else {
                0.
            })
        });
        let pose = detail.as_ref().map(|d| {
            if solid_detail {
                d.model.clone()
            } else {
                d.posed(ui.ctx(), self.joinery_dialog.separation)
            }
        });
        let pose = exploded.or(pose);
        let model = pose.as_deref().unwrap_or(model);
        let model_revision = if let Some(preview) = preview.as_ref().filter(|_| !evaluated) {
            self.render_model.update_detail(preview)
        } else if let Some(pose) = &pose {
            self.render_model.update_detail(pose)
        } else if let Some(revision) = source_revision.filter(|_| joint_preview.is_none()) {
            self.render_model
                .update_from_source(self.document_model.shared(), revision)
        } else if let Some(revision) = machining_revision.filter(|_| joint_preview.is_none()) {
            self.render_model
                .update_evaluated(model, revision, joinery_scope)
        } else {
            self.render_model.update(model)
        };
        let empty_selection = BTreeSet::new();
        // Checks reuses the preview slot for proposed and isolated boards.
        // Their highlighted edges belong to the review, never the edit selection.
        let design_checks = self.checking_design();
        let sheet = self.relationships.as_ref().filter(|_| background && !design_checks);
        let inspecting = sheet.is_some();
        let focus = sheet.filter(|view| self.doc.display.show_relationships && view.focuses_parts());
        // Reuse retained selection/hover rendering for solid references.
        let solid_target = |id:&u64| model.faces.contains_key(id) || model.objects.contains_key(id);
        // Keep the active source highlighted while the user chooses a rule
        // or reference. It may have been chosen in the sheet instead of the scene.
        let constraint_source = self.pending_relation.and_then(|p| p.source).filter(solid_target)
            .or_else(|| sheet.and_then(|view| view.selection_target())
                .filter(|id| solid_target(id) || model.edges.contains_key(id)))
            .map(|id| BTreeSet::from([id]));
        let source_selection = if design_checks {
            self.checks.focused_parts(self.history_preview.is_some()).unwrap_or(&empty_selection)
        } else if let Some(source) = &constraint_source {
            source
        } else if sheet.is_some_and(|view| !view.keeps_selection())
            || self.history_preview.is_some() || solid_detail || self.pending_relation.is_some()
        {
            &empty_selection
        } else {
            &self.selected
        };
        // Translate stock selection through cached machining provenance. The
        // document keeps its original IDs. Faces resolve to the machined solid;
        // routed edges retain their original path and endpoint controls.
        let rendered_selection = model
            .routing_appearance
            .selection_entities(source_selection);
        let selected = &rendered_selection;
        let solid_sidebar_hover = !design_checks && self.main_section.has_modeling_tools()
            && self.history_preview.is_none()
            && !self.outliner_hover.is_empty();
        // Checks has no outliner. Reuse its inherited interaction channel for
        // pending boards, leaving the selected channel for the explicit pick.
        let mut rendered_hover = model.routing_appearance.render_entities(if design_checks {
            &self.checks.review_parts
        } else {
            &self.outliner_hover
        });
        // Normal hover resolves to the closed group in the editing context.
        // The inherited outliner mask can also highlight a nested part exactly.
        if !design_checks && self.pending_relation.is_some()
            && let Some(id) = self.hover
            && model.objects.contains_key(&id)
        {
            rendered_hover.insert(id);
        }
        if self.history_preview.is_none()
            && !matches!(self.tool, Tool::Router | Tool::Clean)
            && let Some(hover) = self.hover
            && !model.routing_appearance.edge_controls.contains_key(&hover)
            && let Some(derived) = model.routing_appearance.by_source.get(&hover)
        {
            rendered_hover.extend(derived);
        }
        let review_hover = if design_checks {
            let parts = self.checks.hover_parts();
            // A resolved or deferred row can still identify its boards. Only the
            // open review_parts set participates in viewport picking.
            rendered_hover.extend(&parts);
            parts
        } else {
            BTreeSet::new()
        };
        let hover = if self.pending_relation.is_some() {
            self.hover.filter(solid_target)
        } else if inspecting || self.history_preview.is_some() {
            None
        } else {
            self.hover
        };
        let cache_revision = source_revision
            .filter(|_| joint_preview.is_none() && pose.is_none())
            .unwrap_or(model_revision);
        self.entity_cache.update_for_revision(model, cache_revision);
        let entities = &self.entity_cache;
        let constraint_tints = colors.constraint_tints();
        let constraint_focus = focus.map(|view| view.highlighted_parts(model, entities));
        let hidden_wireframes: BTreeSet<_> = if background && !self.doc.display.hidden_objects {
            source_selection
                .intersection(&model.hidden)
                .copied()
                .filter(|&id| {
                    model.objects.contains_key(&id)
                        && entities.get(id).context == Some(id)
                        && Self::inspector_hidden_part(model, id)
                })
                .collect()
        } else {
            BTreeSet::new()
        };
        let joinery_parts = self
            .joinery_edit_members()
            .map(|members| members.map(|id| model.expand_entities(&BTreeSet::from([id]))));
        let stage_joint = self.main_section == MainSection::Joinery && joinery_parts.is_some();
        let joinery_color = |id: u64| {
            joinery_parts.as_ref().and_then(|parts| {
                parts
                    .iter()
                    .position(|part| part.contains(&id))
                    .map(|index| JOINERY_PART_COLORS[index])
            })
        };

        let emphasize_group = joinery_parts.is_some()
            || display_scene::emphasized_group(&self.doc.display, model).is_some();
        let size = dv(rect.size());
        let camera = &self.doc.camera;
        let view = camera.view(size);
        let p = ui.painter().with_clip_rect(rect);
        let mut themed_display =
            display_scene::effective_display(&self.doc.display, model, Appearance::for_ui(ui));
        // Include the effective guide visibility in the retained scene key
        // without changing the user's display preference when switching sections.
        themed_display.wood_joinery = self.joint_indicators_visible();
        themed_display.joinery_exploded &= self.main_section == MainSection::Joinery;
        if self.design_exploded() {
            themed_display.wood_joinery = false;
            themed_display.selected_dimensions = false;
        }
        if joinery_parts.is_some() {
            if themed_display.face_style == benchup_core::FaceStyle::Wireframe {
                themed_display.face_style = benchup_core::FaceStyle::Shaded;
            }
            themed_display.x_ray &= stage_joint;
            if stage_joint {
                themed_display.grid = false;
                themed_display.axes = false;
                themed_display.ground_shadow = false;
                themed_display.grain_direction = false;
            }
            themed_display.shadows = false;
            themed_display.section_fill = false;
        }
        let display = &themed_display;
        let selection_dimension_bounds = if background
            && self.main_section == MainSection::Design
            && display.selected_dimensions
            && self.history_preview.is_none()
            && self.modeling.is_none()
            && !self.tool.is_measuring()
        {
            self.selection_dimensions.bounds(
                &self.doc.model,
                source_revision
                    .or(machining_revision)
                    .unwrap_or(cache_revision),
                source_selection,
                entities,
                display,
            )
        } else {
            None
        };
        let move_axis_guide = if background
            && display.guides
            && self.tool == Tool::Move
            && self.history_preview.is_none()
            && let Some((edit, axis)) = self.modeling.as_ref().zip(self.single_axis_lock())
        {
            let direction = axis.vector();
            let displacement = self
                .modeling_preview_snap()
                .map_or(0., |snap| (snap.point - edit.anchor).dot(direction));
            let extension = camera.distance * 0.5 * if displacement < 0. { -1. } else { 1. };
            Some((
                axis,
                edit.anchor,
                edit.anchor + direction * (displacement + extension),
            ))
        } else {
            None
        };
        let routed = !model.routing_appearance.faces.is_empty();
        let surface_catalog = (matches!(
            display.face_style,
            benchup_core::FaceStyle::Shaded | benchup_core::FaceStyle::Materials
        ) && !display.color_by_tag
            && (self.render_model.has_assigned_stock() || routed))
            .then(|| {
                surface_appearance::Catalog::for_viewport(
                    ui.ctx(),
                    &self.general_settings.stock,
                    &self.time_estimates,
                    model_revision,
                    source_stock,
                )
            });
        if background {
            crate::environment::paint(
                &p,
                rect,
                camera,
                display,
                Appearance::for_ui(ui),
                self.doc.display.shadows,
            );
            if self.gpu_ready
                && display.ground_shadow
                && display.face_style != benchup_core::FaceStyle::Wireframe
            {
                let scale_preview = self
                    .scene_cache
                    .scale_transform
                    .map(|scale| (scale, selected));
                self.scene_cache.ground_shadow.paint(
                    &p,
                    rect,
                    camera,
                    model,
                    entities,
                    model_revision,
                    scale_preview,
                    self.scene_cache.explosion.as_ref(),
                    display,
                    ui.visuals().dark_mode,
                );
            }
        }
        // Drawing previews are tiny additions to the retained GPU scene.
        // Scaling retains the GPU scene and replaces only changed primitives.
        // Other transient previews and annotation layout use the normal path.
        // Plain model redraws retain the complete CPU/GPU mesh until an input
        // affecting its appearance changes. Screen overlays below stay live.
        let cache_static = self.drawing.is_none()
            && (self.modeling.is_none() || self.tool != Tool::Move)
            && self.line_start.is_none()
            && self.measurement.as_ref().is_none_or(|m| {
                m.complete && m.dimension_id.is_some() && self.length_input.trim().is_empty()
            });
        let reference_bounds = self
            .general_settings
            .volume
            .visible
            .then(|| self.general_settings.volume.bounds());
        let has_joint_preview = joint_preview.is_some();
        // Moving parts leaves the rest of the scene unchanged. Copies replace
        // the source as the highlighted parts until they are placed.
        let moving = self
            .modeling
            .as_ref()
            .filter(|_| self.tool == Tool::Move && self.history_preview.is_none());
        let moving_copies: Option<BTreeSet<u64>> = moving
            .filter(|edit| edit.copy && edit.preview.is_some())
            .map(|edit| {
                model
                    .selectable_entities()
                    .into_iter()
                    .filter(|id| !edit.base.contains_entity(id))
                    .collect()
            });
        // Resolve selection against the stock preview. Derived faces from
        // other boards can have higher IDs than any face of the extrusion.
        let pull_selection = self.modeling.as_ref()
            .filter(|_| self.tool == Tool::PushPull && self.history_preview.is_none())
            .map(|edit| {
                let cap = edit.preview.as_ref().and_then(|preview| {
                    preview.faces.keys().rev().copied().find(|id| {
                        !edit.base.faces.contains_key(id) && preview.parent(*id) == preview.edit_context
                    })
                }).or(edit.face);
                cap.into_iter().collect::<BTreeSet<_>>()
            });
        let key = ((self.modeling.is_none() || self.tool == Tool::Scale || moving.is_some()
            || pull_selection.is_some())
            && self.grain_anchor.is_none()
            && self.paste_preview.is_none()
            && (self.measurement.is_none()
                || matches!(self.tool, Tool::TapeMeasure | Tool::Protractor | Tool::Chain | Tool::Lath | Tool::Square | Tool::Compass))
            && self.text_editor.is_none())
        .then(|| renderer::SceneKey {
            stage_joint,
            joinery_members: self.joinery_edit_members(),
            joint_preview,
            model_revision,
            edit_context: model.edit_context,
            camera: camera.clone(),
            size,
            pixels_per_point: ui.ctx().pixels_per_point(),
            // The backdrop shadow is drawn separately from the cached mesh.
            display: benchup_core::DisplaySettings {
                ground_shadow: false,
                ..display.clone()
            },
            surface_catalog: surface_catalog.clone(),
            appearance: Appearance::for_ui(ui),
            reference_bounds,
            tool: self.tool,
            selected: moving_copies.or_else(|| pull_selection.clone()).unwrap_or_else(|| selected.clone()),
            hidden_wireframes: hidden_wireframes.clone(),
            hover,
            // Reuse the inherited owner mask for constraint focus. The shader
            // distinguishes it from hover without replacing any geometry.
            constraint_focus,
            outliner_hover: focus.map_or(&rendered_hover, |view| &view.parts).clone(),
            solid_sidebar_hover: focus.is_none() && solid_sidebar_hover,
            design_checks,
            review_hover: review_hover.clone(),
            erasing: match &self.gesture {
                Some(Gesture {
                    kind: GestureKind::Erase { ids },
                    ..
                }) => ids.clone(),
                _ => BTreeSet::new(),
            },
        });
        if renderer::dense_scene(model, self.software_adapter) || self.tool == Tool::PushPull {
            self.face_cache.update_for_revision(model, cache_revision);
        }
        self.scene_cache.agent_effects = if self.history_preview.is_none() {
            self.agent_link
                .viewport_frame(agent_link::clock(), self.render_model.bounds())
        } else {
            Default::default()
        };
        let resident = key.as_ref().filter(|key| {
            solid_detail || self.scene_cache.explosion.is_some()
                || renderer::resident_capture_supported(
                    key, model, &self.face_cache, !background, self.software_adapter,
                )
        });
        let resident_active = resident.is_some();
        if let Some(key) = resident {
            // Resident painting replaces the image projection used by precision frames.
            self.scene_cache.key = None;
            self.face_cache.update_for_revision(model, cache_revision);
            self.scene_cache
                .prepare_resident(key, model, &self.face_cache, entities, ui);
            let mut references = self.scene_cache.resident_reference_mesh(key, model);
            grid::paint_references(&mut references, ui, camera, display, size, &mut self.render_model);
            if self.general_settings.volume.visible {
                self.general_settings.volume.paint(&mut references);
            }
            self.add_drawing_preview(&mut references, camera, ui);
            if let Some((axis, start, end)) = move_axis_guide {
                references.overlay_line(start, end, 1.5, self.axis_color(axis), false);
            }
            if has_joint_preview {
                self.paint_joinery_extension(&mut references);
            }
            self.scene_cache.paint_resident(
                key,
                model,
                &self.face_cache,
                entities,
                ui,
                rect,
                references,
            );
            self.picking_cache.set_display(display);
            self.picking_cache.update(&self.face_cache);
            self.paint_resident_dimension_labels(&p, rect, model);
        } else if !(cache_static
            && key
                .as_ref()
                .is_some_and(|key| self.scene_cache.repaint(key, &p, rect)))
        {
            let emphasized_entities: BTreeSet<u64> = if let Some(parts) = &joinery_parts {
                parts
                    .iter()
                    .flat_map(|part| part.iter().copied())
                    .chain(
                        detail
                            .iter()
                            .flat_map(|detail| detail.connectors.iter().copied()),
                    )
                    .collect()
            } else if emphasize_group {
                model.expand_entities(&model.edit_context.into_iter().collect())
            } else {
                BTreeSet::new()
            };
            let selected_entities = if self.history_preview.is_some() && !self.checking_design() {
                BTreeSet::new()
            } else if let Some(pull_selection) = pull_selection {
                pull_selection
            } else if let Some(edit) = self.modeling.as_ref().filter(|edit| edit.copy) {
                let copies = model
                    .selectable_entities()
                    .into_iter()
                    .filter(|id| !edit.base.contains_entity(id))
                    .collect();
                model.expand_entities(&copies)
            } else {
                model.expand_entities(selected)
            };
            // Keep the moving selection solid while exposing surrounding geometry.
            // Derive this every frame so selecting after entering Move works too.
            let move_x_ray = display.move_wireframe
                && self.tool == Tool::Move
                && self.paste_preview.is_none()
                && !selected_entities.is_empty();
            let mut mesh = renderer::Mesh::cached(camera, size, &mut self.scene_cache);
            mesh.remap_agent_effects(model);
            mesh.set_scene_clip_planes(
                camera,
                renderer::include_reference_bounds(self.render_model.bounds(), reference_bounds),
            );
            mesh.set_reference_bounds(reference_bounds);
            mesh.reference_image_depth_bounds(model);
            mesh.set_pixels_per_point(ui.ctx().pixels_per_point());
            mesh.set_display(display);
            mesh.enable_gpu_edge_occlusion();
            if !background && display.face_style == benchup_core::FaceStyle::HiddenLine && !display.x_ray {
                mesh.use_paper_edge_ink();
            }
            mesh.set_annotation_occlusion_enabled(
                !model.dimensions.is_empty()
                    || !model.texts.is_empty()
                    || self.measurement.is_some()
                    || self.text_editor.is_some()
                    || self.paste_preview.is_some(),
            );
            #[cfg(not(target_arch = "wasm32"))]
            let grid_profile = viewport_benchmark::scope("grid");
            grid::paint_references(&mut mesh, ui, camera, display, size, &mut self.render_model);
            #[cfg(not(target_arch = "wasm32"))]
            drop(grid_profile);
            #[cfg(not(target_arch = "wasm32"))]
            let face_profile = viewport_benchmark::scope("faces");
            {
                #[cfg(not(target_arch = "wasm32"))]
                let _profile = viewport_benchmark::scope("face_cache");
                self.face_cache.update_for_revision(model, cache_revision);
            }
            if let Some((prepared_display, mut shadows)) = prepared_shadows {
                // Adopt only the partitions computed with the current shadow
                // and visibility settings, paired with this completed model.
                if prepared_display.shadows == display.shadows
                    && (prepared_display.shadow_darkness > 0.) == (display.shadow_darkness > 0.)
                    && prepared_display.sun_angle == display.sun_angle
                    && prepared_display.sun_elevation == display.sun_elevation
                    && prepared_display.section_limits() == display.section_limits()
                    && prepared_display.hidden_objects == display.hidden_objects
                    && prepared_display.hidden_geometry == display.hidden_geometry
                    && (prepared_display.face_style == benchup_core::FaceStyle::Wireframe)
                        == (display.face_style == benchup_core::FaceStyle::Wireframe)
                {
                    shadows.adopt_revision(self.face_cache.revision());
                    self.shadow_cache = shadows;
                }
            }
            {
                #[cfg(not(target_arch = "wasm32"))]
                let _profile = viewport_benchmark::scope("shadow_update");
                self.shadow_cache
                    .update(&self.face_cache, entities, display);
            }
            let mut visible_faces: Vec<_> = model
                .faces
                .values()
                .filter(|f| entities.get(f.id).displayed(display))
                .filter(|f| {
                    !emphasize_group
                        || emphasized_entities.contains(&f.id)
                        || (joinery_parts.is_none()
                            && solid_sidebar_hover
                            && entities.in_set(f.id, &rendered_hover))
                })
                .map(|face| {
                    (
                        face,
                        if display.x_ray || move_x_ray {
                            view.view_distance(self.face_cache.get(face.id).center)
                        } else {
                            0.
                        },
                    )
                })
                .collect();
            if display.x_ray || move_x_ray {
                visible_faces.sort_by(|a, b| b.1.total_cmp(&a.1));
            }
            let lighting = display_scene::FaceLighting::new(camera);
            let erasing = match &self.gesture {
                Some(Gesture {
                    kind: GestureKind::Erase { ids },
                    ..
                }) => Some(ids),
                _ => None,
            };
            let mut face_draws = Vec::new();
            let mut materials =
                surface_appearance::Materials::new(model, entities, surface_catalog.as_deref());
            for (face, _) in visible_faces
                .into_iter()
                .filter(|_| display.face_style != benchup_core::FaceStyle::Wireframe)
            {
                // The image callback supplies this face; keep the frame edges selectable.
                if model.reference_images.contains_key(&face.id) {
                    continue;
                }
                let entity = entities.get(face.id);
                let cached = self.face_cache.get(face.id);
                let normal = cached.normal;
                let outliner_hover = entities.in_set(face.id, &rendered_hover);
                let solid_hover = solid_sidebar_hover && outliner_hover;
                let erasing_face =
                    erasing.is_some_and(|ids| entity.context.is_some_and(|id| ids.contains(&id)));
                let show_finish = entity.context.is_some()
                    && !erasing_face
                    && !solid_hover
                    && (!display.x_ray || self.main_section == MainSection::Joinery)
                    && !entity.entity_hidden
                    && (!move_x_ray || selected_entities.contains(&face.id));
                let (surface, rgb) = materials.appearance(face.id, display, show_finish);
                let connector_color = detail
                    .as_ref()
                    .filter(|detail| detail.connectors.contains(&face.id))
                    .and_then(|_| model.face_colors.get(&face.id))
                    .copied();
                let material = if let Some([r, g, b]) = connector_color {
                    Color32::from_rgb(r, g, b)
                } else if display.face_style == benchup_core::FaceStyle::HiddenLine {
                    let bg = display.background;
                    Color32::from_rgb(bg[0], bg[1], bg[2])
                } else if display.face_style == benchup_core::FaceStyle::Monochrome
                    && normal.dot(camera.toward_eye(model.vertices[&face.vertices[0]].position))
                        < 0.
                {
                    faces.back
                } else if let Some([r, g, b]) = rgb {
                    Color32::from_rgb(r, g, b)
                } else {
                    faces.front
                };
                let highlight = |color: Color32| {
                    if surface.is_some() {
                        let rgb = material.to_array();
                        let [r, g, b] = std::array::from_fn(|i| {
                            (f32::from(rgb[i]) * 0.78 + f32::from(color.to_array()[i]) * 0.22)
                                .round() as u8
                        });
                        Color32::from_rgb(r, g, b)
                    } else {
                        color
                    }
                };
                let color = if let Some(view) = focus {
                    if !entities.in_set(face.id, &view.parts) {
                        material.lerp_to_gamma(model_colors.canvas, 0.60)
                    } else if let Some(index) = constraint_focus.and_then(|parts| {
                        let owner = entities.parent(face.id)?;
                        parts.iter().position(|id| *id == owner)
                    }) {
                        let (color, tint) = constraint_tints[index];
                        material.lerp_to_gamma(color, tint)
                    } else {
                        material
                    }
                } else if design_checks && selected_entities.contains(&face.id) {
                    let amount = if entities.in_set(face.id, &review_hover) { 0.66 } else { 0.48 };
                    material.lerp_to_gamma(crate::theme::CHECK_TINT, amount)
                } else if design_checks && outliner_hover && entities.in_set(face.id, &review_hover) {
                    material.lerp_to_gamma(ACCENT, 0.32)
                } else if design_checks && outliner_hover {
                    material
                } else if entity.context.is_none() && !outliner_hover {
                    faces.inactive
                } else if erasing_face {
                    Color32::from_rgb(220, 91, 76)
                } else if self.tool == Tool::Paint
                    && model.face_colors.contains_key(&face.id)
                    && !outliner_hover
                {
                    material
                } else if solid_hover {
                    faces.hovered
                } else if let Some(color) = joinery_color(face.id) {
                    let tint = if stage_joint { JOINERY_PART_TINT } else { 0.25 };
                    material.lerp_to_gamma(color, tint)
                } else if selected_entities.contains(&face.id) {
                    highlight(faces.selected)
                } else if hover.is_some() && hover == entity.context
                    || hover == Some(face.id)
                    || outliner_hover
                {
                    highlight(faces.hovered)
                } else {
                    material
                };
                let color = if display.face_style == benchup_core::FaceStyle::HiddenLine {
                    color
                } else {
                    lighting.shade(color, normal, model.vertices[&face.vertices[0]].position)
                };
                let transparent = display.x_ray
                    && !solid_hover
                    && (!stage_joint || joinery_color(face.id) == Some(JOINERY_PART_COLORS[1]));
                let color = if transparent
                    || entity.entity_hidden
                    || (move_x_ray && !selected_entities.contains(&face.id))
                {
                    color.gamma_multiply(0.18)
                } else {
                    color
                };
                face_draws.push(renderer::FaceDraw {
                    face,
                    cached,
                    color,
                    smooth: (model.routing_appearance.faces.contains(&face.id)
                        || display.smooth_curves && cached.is_curved())
                        .then_some((model, &lighting)),
                    surface: surface.map(|mut surface| {
                        surface.params[3] = lighting.finish_highlight(
                            surface.params[3],
                            normal,
                            model.vertices[&face.vertices[0]].position,
                        );
                        surface
                    }),
                    shadow: self.shadow_cache.get(face.id).map(|shadow| {
                        (
                            shadow,
                            display_scene::shadow_color(color, display.shadow_darkness),
                        )
                    }),
                });
            }
            {
                #[cfg(not(target_arch = "wasm32"))]
                let _profile = viewport_benchmark::scope("face_emit");
                mesh.draw_faces(&face_draws);
            }
            mesh.set_entity(None);
            display_scene::paint_sections(
                &mut mesh,
                &mut self.section_cache,
                camera,
                model,
                &self.face_cache,
                entities,
                display,
                &faces,
            );
            if self.general_settings.volume.visible {
                self.general_settings.volume.paint(&mut mesh);
            }
            let grain_preview = self
                .history_preview
                .is_none()
                .then(|| self.grain_preview_axes())
                .unwrap_or_default();
            grain_direction::paint(&mut mesh, model, &face_draws, display, &grain_preview);
            #[cfg(not(target_arch = "wasm32"))]
            drop(face_profile);
            let profiles = {
                #[cfg(not(target_arch = "wasm32"))]
                let _profile = viewport_benchmark::scope("profile_edges");
                if display.profiles && !emphasize_group {
                    display_scene::profile_edges(model, camera, &self.face_cache, entities, display)
                } else {
                    BTreeSet::new()
                }
            };
            // Resolve ordinary edges in f64 before drawing selected strokes.
            // GPU depth alone can round nearby edges to the same value, letting
            // the wider selection color overwrite a nearer object's outline.
            for selected_pass in [false, true] {
                if selected_pass {
                    mesh.begin_selected_edges();
                    if selected_entities.is_empty() && hidden_wireframes.is_empty() {
                        continue;
                    }
                }
                #[cfg(not(target_arch = "wasm32"))]
                let style_profile = viewport_benchmark::scope("edge_styles");
                let mut edge_draws = Vec::new();
                let mut wireframe_draws = Vec::new();
                let related = model.related_edges();
                for e in renderer::stroke_edges(model) {
                    let entity = entities.get(e.id);
                    let curve = display.smooth_curves && self.face_cache.is_smooth(e.a, e.b);
                    let smooth = model.routing_appearance.smooth_edges.contains(&e.id)
                        || curve && !self.selected.contains(&e.id) && hover != Some(e.id);
                    if !entity.displayed(display) {
                        if !smooth
                            && selected_pass
                            && !hidden_wireframes.is_empty()
                            && entity
                                .hidden_wireframe_owner()
                                .is_some_and(|owner| hidden_wireframes.contains(&owner))
                        {
                            let (a, b) = model.points(e);
                            wireframe_draws.push(renderer::EdgeDraw {
                                review_dash: false,
                                id: e.id,
                                key: (e.a.min(e.b), e.a.max(e.b)),
                                points: [a, b],
                                width: 3.,
                                color: ACCENT,
                                back: false,
                                visible: true,
                                decorate: false,
                                overlay: display.x_ray
                                    || display.face_style == benchup_core::FaceStyle::Wireframe,
                            });
                        }
                        continue;
                    }
                    let selected = selected_entities.contains(&e.id);
                    if selected != selected_pass {
                        continue;
                    }
                    if smooth
                        && !profiles.contains(&e.id)
                        && !display_scene::edge_is_profile(
                            model,
                            e,
                            camera.toward_eye(model.vertices[&e.a].position),
                            &self.face_cache,
                            entities,
                            display,
                        )
                    {
                        continue;
                    }
                    let emphasized = emphasized_entities.contains(&e.id);
                    if stage_joint && !emphasized {
                        continue;
                    }
                    let root = entity.context;
                    let outliner_hover = entities.in_set(e.id, &rendered_hover);
                    let solid_hover = solid_sidebar_hover && outliner_hover;
                    let muted =
                        emphasize_group && !emphasized && (!solid_hover || joinery_parts.is_some());
                    let hover = outliner_hover
                        || hover.is_some()
                            && (hover == root
                                || matches!(self.tool, Tool::Router | Tool::Clean)
                                    && hover == Some(e.id));
                    let pending =
                        erasing.is_some_and(|ids| root.is_some_and(|id| ids.contains(&id)));
                    let review = design_checks && outliner_hover && !selected;
                    let review_dash = review && !entities.in_set(e.id, &review_hover);
                    let color = if design_checks && selected {
                        crate::theme::CHECK_FOCUS
                    } else if review {
                        ACCENT
                    } else if focus.is_some_and(|view| !entities.in_set(e.id, &view.parts)) {
                        model_colors.muted.gamma_multiply(0.55)
                    } else if muted {
                        model_colors.muted.gamma_multiply(0.55)
                    } else if root.is_none() && !outliner_hover {
                        if ui.visuals().dark_mode {
                            model_colors.border
                        } else {
                            Color32::from_rgb(184, 193, 181)
                        }
                    } else if pending {
                        Color32::from_rgb(220, 91, 76)
                    } else if solid_hover {
                        model_colors.green
                    } else if entity.locked {
                        Color32::from_rgb(90, 133, 176)
                    } else if joinery_color(e.id).is_some() {
                        model_colors.ink
                    } else if selected {
                        ACCENT
                    } else if hover
                        && matches!(self.tool, Tool::Erase | Tool::Router | Tool::Clean)
                        && !outliner_hover
                    {
                        ACCENT
                    } else if hover {
                        model_colors.green
                    } else {
                        model_colors.ink
                    };
                    let (a, b) = model.points(e);
                    // Emphasis changes the surrounding geometry, preserving interaction feedback.
                    let active = selected || hover || pending;
                    let width = if design_checks && selected {
                        3.5
                    } else if review_dash {
                        2.25
                    } else if stage_joint && !solid_hover {
                        1.1
                    } else if muted {
                        1.
                    } else if active {
                        3.
                    } else if profiles.contains(&e.id) {
                        display.profile_width
                    } else {
                        1.8
                    };
                    let constrained = !design_checks && (model.constraints.contains_key(&e.id) || related.contains(&e.id));
                    let width = if display.depth_cue && !active && !emphasize_group {
                        width
                            * (camera.distance / view.view_distance((a + b) * 0.5).max(0.01))
                                .clamp(0.35, 1.8)
                    } else {
                        width
                    };
                    let color =
                        if display.color_by_tag && !active && (!emphasize_group || emphasized) {
                            entity
                                .tag_color
                                .map(|c| Color32::from_rgb(c[0], c[1], c[2]))
                                .unwrap_or(color)
                        } else {
                            color
                        };
                    edge_draws.push(renderer::EdgeDraw {
                        review_dash,
                        id: e.id,
                        key: (e.a.min(e.b), e.a.max(e.b)),
                        points: [a, b],
                        width: if constrained { width.max(if active { 4.25 } else { 3.25 }) } else { width },
                        color,
                        back: display.back_edges || entity.entity_hidden,
                        visible: !entity.entity_hidden
                            && (display.edges
                                || emphasize_group
                                || profiles.contains(&e.id)
                                || active
                                || display.face_style == benchup_core::FaceStyle::Wireframe),
                        overlay: (display.x_ray && !solid_hover)
                            || (move_x_ray && !selected)
                            || display.face_style == benchup_core::FaceStyle::Wireframe,
                        decorate: !model.routing_appearance.edges.contains(&e.id),
                    });
                }
                #[cfg(not(target_arch = "wasm32"))]
                drop(style_profile);
                mesh.draw_edges(&edge_draws, display.extensions, display.endpoints);
                if !wireframe_draws.is_empty() {
                    mesh.draw_edges(&wireframe_draws, false, false);
                }
            }
            self.add_route_selection(&mut mesh, camera, model, model_colors.accent, model_colors.green);
            self.add_drawing_preview(&mut mesh, camera, ui);
            if let Some(preview) = &self.paste_preview {
                self.paste_face_cache.update(&preview.clipboard.model);
                let offset = preview.point - preview.clipboard.anchor;
                for face in preview
                    .clipboard
                    .model
                    .faces
                    .values()
                    .filter(|f| !preview.clipboard.model.is_hidden(f.id))
                {
                    for triangle in &self.paste_face_cache.get(face.id).triangles {
                        mesh.world_triangle(camera, triangle.map(|p| p + offset), faces.paste);
                    }
                }
                for edge in renderer::stroke_edges(&preview.clipboard.model)
                    .filter(|e| !preview.clipboard.model.is_hidden(e.id))
                {
                    let (a, b) = preview.clipboard.model.points(edge);
                    mesh.world_line(camera, a + offset, b + offset, 2.4, model_colors.green);
                }
            }
            mesh.set_entity(None);
            if let Some((axis, start, end)) = move_axis_guide {
                mesh.overlay_line(start, end, 1.5, self.axis_color(axis), false);
            }
            if pose.is_none() {
                self.paint_joint_highlights(&mut mesh, model, display, ui.visuals().dark_mode);
            }
            if has_joint_preview {
                self.paint_joinery_extension(&mut mesh);
            }
            let annotations = {
                #[cfg(not(target_arch = "wasm32"))]
                let _profile = viewport_benchmark::scope("annotations");
                mesh.occlude_annotations_with_edges();
                let mut shapes = self.dimension_shapes(&mut mesh, &p, rect, model);
                shapes.extend(self.text_shapes(&mut mesh, &p, rect, model));
                shapes
            };
            {
                #[cfg(not(target_arch = "wasm32"))]
                let _profile = viewport_benchmark::scope("mesh_prepare");
                mesh.paint_cached(&p, rect, &mut self.scene_cache);
            }
            p.extend(annotations.iter().cloned());
            self.scene_cache
                .remember_frame(key.filter(|_| cache_static), &p, rect, annotations);
        }
        // Hovering a nested edge must not invalidate the entire stock mesh.
        // Replay the two highlighted edges separately on both render paths.
        if let Some(pick) = self.pending_relation
            && self.history_preview.is_none()
        {
            let hovered = self.hover;
            for (id,reference) in [(pick.source,false),(hovered,true)] {
                if let Some(v)=id.and_then(|id|self.doc.model.vertices.get(&id))
                    && let Some(pixel)=camera.project(v.position,dv(rect.size())) {
                    parametric::point_marker(&p,rect.min+pv(pixel),reference,&Palette::for_ui(ui));
                }
            }
            let segments = [pick.source, hovered].map(|id| {
                let edge = self.doc.model.edges.get(&id?)?;
                let (a, b) = self.doc.model.points(edge);
                display.section_segment(a, b)
            });
            self.relation_overlay.get_or_insert_default().paint(&p, rect, camera, segments);
        }
        // The scene key stays constant while the cursor travels across one
        // face. Keep the small, moving drill marker out of cached scene frames.
        if self.main_section == MainSection::Shaping && self.history_preview.is_none()
            && (self.drilling() && self.drill_placement().is_some()
                || self.hover.is_some_and(|id| self.shaping_lists.drills.contains_key(&id))
                || self.selected_drill().is_some())
        {
            // A face-aligned grid stays fixed even as the pointer moves. Reuse
            // its GPU callback until the layout, display or camera changes.
            let scale = ui.ctx().pixels_per_point();
            let preview = self.drill_preview_key(camera, size, scale, display, model_colors.accent, model_colors.green);
            if preview.is_none() || self.drill_preview_key.as_deref() != preview.as_ref()
                || !self.drill_overlay.repaint_overlay(&p, rect, camera)
            {
                let mut overlay = renderer::Mesh::cached(camera, size, &mut self.drill_overlay);
                overlay.set_pixels_per_point(scale);
                overlay.set_display(display);
                self.drill_overlay_lines(&mut overlay, model_colors.accent, model_colors.green, preview.as_ref());
                overlay.paint_cached(&p, rect, &mut self.drill_overlay);
                self.drill_preview_key = preview.map(Box::new);
            }
        }
        self.scene_cache.last_edit_context = model.edit_context;
        #[cfg(target_arch = "wasm32")]
        web_viewport_benchmark::record_view(
            camera,
            ui.ctx(),
            resident_active,
            selected.len(),
            model.edit_context,
        );
        crate::reference_image_gpu::paint(
            &p,
            rect,
            model,
            entities,
            self.scene_cache.image_projection(),
            display,
            &self.images.gpu,
            self.image_appearance_preview(),
        );
        renderer::agent_effects::paint(
            &p,
            rect,
            camera,
            &self.scene_cache.agent_effects,
            colors.paper,
            &self.scene_cache.agent_effects_cache,
        );
        if !self.design_exploded() && !self.checking_design() {
            self.paint_fasteners(&p, rect, model);
            // Design places machining warnings below its wrapping viewport controls.
            if self.main_section != MainSection::Design {
                self.paint_joinery(&p, rect);
            }
        }
        let screen = |point: DVec3| view.project(point).map(|v| rect.min + pv(v));
        if !resident_active {
            self.picking_cache.set_display(display);
            self.picking_cache.update(&self.face_cache);
        }
        if display.group_names {
            #[cfg(not(target_arch = "wasm32"))]
            let _profile = viewport_benchmark::scope("group_labels");
            let markers = self.group_marker_cache.update(model, model_revision);
            for marker in markers.iter() {
                let Some(object) = model.objects.get(&marker.id).filter(|object| {
                    matches!(object.kind, benchup_core::ObjectKind::Group)
                        && entities.get(object.id).context == Some(object.id)
                        && !object.name.trim().is_empty()
                        && entities.get(object.id).displayed(display)
                }) else {
                    continue;
                };
                if let Some(position) = self
                    .picking_cache
                    .marker_visible(
                        &self.face_cache,
                        entities,
                        camera,
                        size,
                        marker.point,
                        &marker.owners,
                    )
                    .then(|| screen(marker.point))
                    .flatten()
                {
                    if rect.contains(position) {
                        let is_selected = selected.contains(&object.id);
                        let foreground = if is_selected {
                            Color32::WHITE
                        } else {
                            colors.ink
                        };
                        let background = if is_selected { ACCENT } else { colors.paper };
                        let galley = p.layout_no_wrap(
                            object.name.clone(),
                            egui::FontId::proportional(text_size::BODY),
                            foreground,
                        );
                        let label = egui::Rect::from_center_size(position, galley.size());
                        p.rect_filled(label.expand2(egui::vec2(5., 3.)), 3., background);
                        p.galley(label.min, galley, foreground);
                    }
                }
            }
        }

        if let Some((lo, hi)) = if resident_active {
            model.edit_context.and_then(|id| {
                self.scene_cache
                    .resident_context_bounds(id, model, entities)
            })
        } else {
            self.scene_cache
                .context_bounds(model, &self.face_cache, entities, model_revision)
        } {
            let padding = ((hi - lo).max_element() * 0.04).max(0.05);
            let lo = lo - DVec3::splat(padding);
            let hi = hi + DVec3::splat(padding);
            let corner = |i: usize| {
                DVec3::new(
                    if i & 1 == 0 { lo.x } else { hi.x },
                    if i & 2 == 0 { lo.y } else { hi.y },
                    if i & 4 == 0 { lo.z } else { hi.z },
                )
            };
            for i in 0..8 {
                for axis in 0..3 {
                    if i & (1 << axis) != 0 {
                        continue;
                    }
                    if let Some((a, b)) = camera.segment(corner(i), corner(i | (1 << axis)), size) {
                        p.extend(egui::Shape::dashed_line(
                            &[rect.min + pv(a), rect.min + pv(b)],
                            Stroke::new(1., colors.muted),
                            4.,
                            4.,
                        ));
                    }
                }
            }
        }
        if display.axes {
            grid::paint_origin(&p, rect, &view, colors.muted, |ray| {
                self.picking_cache
                    .nearest(&self.face_cache, entities, ray, false)
                    .map(|(_, distance, _)| distance)
            });
        }
        // Retained scenes draw endpoint handles directly from the GPU edge
        // buffer. Dense selections must not generate millions of egui vertices.
        for id in selected.iter().filter(|_| !resident_active) {
            let points = model
                .routing_appearance
                .endpoint_control(*id)
                .filter(|control| {
                    !control.hidden && control.parent.is_none_or(|parent| !model.is_hidden(parent))
                })
                .map(|control| control.points)
                .or_else(|| {
                    model
                        .edges
                        .get(id)
                        .filter(|_| !model.routing_appearance.sources.contains_key(id))
                        .map(|edge| {
                            let (a, b) = model.points(edge);
                            [a, b]
                        })
                });
            if let Some(points) = points {
                for pt in points {
                    if let Some(point) = screen(pt) {
                        p.circle_filled(point, 3., colors.paper);
                        p.circle_stroke(point, 3., Stroke::new(1.3, colors.accent));
                    }
                }
            }
        }
        if self.history_preview.is_some() {
            return;
        }
        let guide = self
            .active_drawing_guide()
            .map(|g| (g.origin, g.axis))
            .or_else(|| {
                if !self.tool.is_drawing() && self.tool != Tool::GrainDirection {
                    return None;
                }
                match self.line_preview_snap()?.kind {
                    Inference::OnAxis(axis) => Some((DVec3::ZERO, axis)),
                    Inference::Axis(axis) => self
                        .trace_start()
                        .or_else(|| self.drawing.as_ref().map(|d| d.origin))
                        .map(|origin| (origin, axis)),
                    _ => self
                        .preview_alignment()
                        .zip(self.trace_start())
                        .map(|(axis, start)| (start, axis)),
                }
            });
        let combined: Vec<_> = self
            .active_drawing_axis_guides()
            .map(|g| (g.origin, g.axis))
            .collect();
        for (origin, axis) in combined
            .iter()
            .copied()
            .chain(guide.filter(|_| combined.is_empty()))
            .filter(|_| display.guides)
        {
            let extent = axis.vector() * camera.distance * 5.;
            if let Some((a, b)) = camera.segment(origin - extent, origin + extent, size) {
                let a = rect.min + pv(a);
                let b = rect.min + pv(b);
                let length = a.distance(b);
                for step in 0..(length / 10.).ceil() as usize {
                    let from = (step as f32 * 10. / length).min(1.);
                    let to = ((step as f32 * 10. + 4.) / length).min(1.);
                    p.line_segment(
                        [a.lerp(b, from), a.lerp(b, to)],
                        Stroke::new(1., self.axis_color(axis).gamma_multiply(0.55)),
                    );
                }
            }
            if self.drawing_guide.is_some() || !combined.is_empty() {
                if let Some(point) = screen(origin) {
                    p.circle_filled(point, 3., colors.paper);
                    p.circle_stroke(point, 3., Stroke::new(1.5, self.axis_color(axis)));
                }
            }
        }
        if let Some((source, target)) = self.active_drawing_projection().filter(|_| display.guides)
        {
            let color = self
                .lock
                .map(|axis| self.axis_color(axis))
                .unwrap_or_else(|| self.inference_color());
            if let Some((a, b)) = camera.segment(source, target, size) {
                p.extend(egui::Shape::dashed_line(
                    &[rect.min + pv(a), rect.min + pv(b)],
                    Stroke::new(1.2, color),
                    4.,
                    4.,
                ));
            }
            if let Some(point) = screen(source) {
                p.circle_filled(point, 3., colors.paper);
                p.circle_stroke(point, 3., Stroke::new(1.5, color));
            }
        }
        if matches!(self.tool, Tool::PushPull | Tool::Offset)
            && let Some(edit) = &self.modeling
            && let Some(snap) = edit.snap
        {
            let color = self.inference_color();
            if display.guides {
                let end = edit.offset.as_ref().map_or_else(
                    || edit.anchor + edit.direction * edit.value,
                    |offset| offset.marker(edit.value),
                );
                if let Some((a, b)) = camera.segment(snap.point, end, size) {
                    p.extend(egui::Shape::dashed_line(
                        &[rect.min + pv(a), rect.min + pv(b)],
                        Stroke::new(1.2, color),
                        4.,
                        4.,
                    ));
                }
            }
        }
        let modeling_anchor = show_live_snap
            && matches!(
                self.tool,
                Tool::Move | Tool::Rotate | Tool::Scale | Tool::Offset | Tool::PushPull
            )
            && self.modeling.is_none()
            && self.paste_preview.is_none()
            && !self.navigating()
            && p.ctx()
                .input(|i| i.pointer.hover_pos())
                .is_some_and(|pos| rect.contains(pos));
        let modeling_start = self
            .modeling
            .as_ref()
            .filter(|_| {
                matches!(
                    self.tool,
                    Tool::Move | Tool::Rotate | Tool::Scale | Tool::Offset | Tool::PushPull
                )
            })
            .map(|edit| edit.anchor);
        if self.tool.is_drawing()
            || matches!(self.tool, Tool::Text | Tool::GrainDirection)
            || modeling_anchor
            || modeling_start.is_some()
        {
            let start = self
                .trace_start()
                .or(self.drawing.as_ref().map(|d| d.origin))
                .or_else(|| {
                    (self.tool == Tool::Text)
                        .then(|| self.measurement.as_ref()?.points.first().copied())
                        .flatten()
                })
                .or(modeling_start)
                .filter(|_| !modeling_anchor);
            let arc_end = self.drawing.as_ref().and_then(|drawing| drawing.arc_end);
            for point in start.into_iter().chain(arc_end).filter_map(screen) {
                p.circle_filled(point, 3.5, colors.paper);
                let color = move_axis_guide.map_or(colors.ink, |(axis, ..)| self.axis_color(axis));
                p.circle_stroke(point, 3.5, Stroke::new(1.5, color));
            }
            if let Some((axis, start, end)) = move_axis_guide
                && let Some((a, b)) = display.section_segment(start, end)
                && let Some((a, b)) = view.segment(a, b)
                && a.distance_squared(b) > 40. * 40.
            {
                // The guide is in the scene mesh. Its small label uses the
                // same GPU font atlas as the other viewport readouts.
                let color = self.axis_color(axis).lerp_to_gamma(colors.ink, 0.45);
                let label = p.layout_no_wrap(
                    viewports::axis_name(axis).into(),
                    FontId::proportional(text_size::SECONDARY),
                    color,
                );
                let badge_size = label.size() + egui::vec2(29., 8.);
                let available = rect.shrink(4.);
                if badge_size.x <= available.width() && badge_size.y <= available.height() {
                    let at = rect.min + pv(a.lerp(b, 0.83)) + egui::vec2(8., -badge_size.y - 6.);
                    let at = at.clamp(available.min, available.max - badge_size);
                    let badge = Rect::from_min_size(at, badge_size);
                    p.rect(
                        badge,
                        9,
                        colors.surface,
                        Stroke::new(1., colors.border),
                        egui::StrokeKind::Inside,
                    );
                    icons::sized_line_icon(
                        &p,
                        at + egui::vec2(11., badge.height() * 0.5),
                        "lock",
                        color,
                        18.,
                    );
                    p.galley(at + egui::vec2(22., 4.), label, color);
                }
            }
            let live_snap = if !show_live_snap {
                None
            } else if modeling_start.is_some() {
                self.modeling_preview_snap()
            } else {
                self.line_preview_snap()
            };
            if let Some(snap) = live_snap {
                if let Some(point) = screen(snap.point) {
                    let color = self.snap_marker(&p, point, colors.paper, snap,
                        self.lock.filter(|_| self.tool != Tool::Line && !modeling_anchor));
                    let label: String = if modeling_anchor
                        || move_axis_guide.is_some()
                        || (self.tool == Tool::GrainDirection && self.grain_anchor.is_none())
                    {
                        snap.kind.label().into()
                    } else if let Some(normal) = self.plane_lock() {
                        tr!(
                            "app.plane_locked",
                            match normal {
                                Axis::X => "YZ",
                                Axis::Y => "XZ",
                                Axis::Z => "XY",
                            }
                        )
                    } else if let Some(axis) = self.lock {
                        if self.tool.is_drawing() && self.tool != Tool::Line {
                            tr!("app.plane_locked_2", axis.label())
                        } else {
                            tr!("app.locked_2", axis.label())
                        }
                    } else {
                        snap.kind.label().into()
                    };
                    let at = point
                        + if modeling_anchor || modeling_start.is_some() {
                            egui::vec2(45., 18.)
                        } else {
                            egui::vec2(14., 16.)
                        };
                    if move_axis_guide.is_none()
                        || !matches!(
                            snap.kind,
                            Inference::Plane | Inference::Axis(_) | Inference::OnAxis(_)
                        )
                    {
                        Self::snap_badge(&p, at, colors.paper, color, &label);
                    }
                    // The floating dimension box replaces this inline length.
                    if let Some(start) =
                        self.line_start.filter(|_| !display.dimension_input_overlay)
                    {
                        if let Some(a) = screen(start) {
                            // Keep the length clear of the endpoint's inference
                            // tooltip, including short vertical previews.
                            let offset = if (point.x - a.x).abs() < (point.y - a.y).abs() {
                                egui::vec2(-44., 0.)
                            } else {
                                egui::vec2(0., -16.)
                            };
                            let at = a.lerp(point, 0.5) + offset;
                            p.text(
                                at,
                                Align2::CENTER_CENTER,
                                self.doc
                                    .display
                                    .units
                                    .format_length(start.distance(snap.point)),
                                FontId::monospace(text_size::SMALL),
                                colors.ink,
                            );
                        }
                    }
                }
            } else if modeling_anchor
                && matches!(self.tool, Tool::PushPull | Tool::Offset)
                && let Some(point) = p.ctx().input(|i| i.pointer.hover_pos())
            {
                // Above the drawing-plane horizon there is no world target,
                // but the cursor's anchor marker must remain visible.
                p.circle_stroke(point, 4., Stroke::new(1.5, self.inference_color()));
            }
        }
        if let Some(Gesture {
            start,
            last,
            kind: GestureKind::Select { .. },
            ..
        }) = &self.gesture
        {
            if start.distance(*last) > 4. {
                let r = Rect::from_two_pos(*start, *last);
                let color = Color32::from_rgb(89, 136, 173);
                p.rect_filled(r, 0, color.gamma_multiply(0.1));
                p.rect_stroke(r, 0, Stroke::new(1., color), egui::StrokeKind::Inside);
            }
        }
        if let Some(edit) = &self.modeling {
            let text = edit.error.map(str::to_owned).unwrap_or_else(|| {
                let value = precision::modeling_value_with_units(
                    self.tool,
                    &self.length_input,
                    self.doc.display.units,
                )
                .unwrap_or(edit.value);
                if self.tool == Tool::Rotate {
                    if edit
                        .rotation
                        .as_ref()
                        .is_some_and(|rotation| rotation.reference.is_none())
                    {
                        tr!("app.click_a_reference_point_away_from_the_pivot_2").into()
                    } else {
                        tr!(
                            "app.click_to_confirm_esc_to_cancel",
                            self.doc.display.units.format_angle(value)
                        )
                    }
                } else if self.tool == Tool::Scale {
                    tr!("app.click_to_confirm_esc_to_cancel_2", value = value)
                } else {
                    let alignment = if edit.guides.len() > 1 && self.length_input.is_empty() {
                        tr!(
                            "app.aligned",
                            edit.guides
                                .iter()
                                .map(|g| match g.axis {
                                    Axis::X => "X",
                                    Axis::Y => "Y",
                                    Axis::Z => "Z",
                                })
                                .collect::<Vec<_>>()
                                .join(" + ")
                        )
                    } else {
                        String::new()
                    };
                    tr!(
                        "app.click_to_confirm_esc_to_cancel_3",
                        if self.tool == Tool::Move {
                            if edit.copy {
                                tr!("app.copy")
                            } else {
                                tr!("app.move")
                            }
                        } else if self.tool == Tool::PushPull && edit.keep_starting_face {
                            tr!("app.new_faces")
                        } else {
                            ""
                        },
                        if self.tool == Tool::PushPull {
                            self.push_pull_readout(edit, value)
                        } else {
                            self.doc.display.units.format_length(value)
                        },
                        alignment = alignment,
                    )
                }
            });
            let galley = p.layout(
                text,
                FontId::monospace(text_size::SECONDARY),
                if edit.error.is_some() {
                    colors.accent
                } else {
                    colors.ink
                },
                axis_lock_bar.map_or(f32::INFINITY, |_| (rect.width() - 24.).max(1.)),
            );
            let at = axis_lock_bar.map_or_else(
                || egui::pos2(rect.left() + 20., rect.bottom() - 40.),
                |bar| {
                    egui::pos2(
                        (bar.center().x - galley.size().x * 0.5).max(rect.left() + 10.),
                        bar.top() - galley.size().y - 14.,
                    )
                },
            );
            p.rect_filled(
                Rect::from_min_size(
                    at - egui::vec2(8., 6.),
                    galley.size() + egui::vec2(16., 12.),
                ),
                5,
                colors.paper,
            );
            p.galley(at, galley, colors.ink);
            if self.tool == Tool::Rotate {
                self.paint_rotation(&p, rect);
            }
            if matches!(self.tool, Tool::Move | Tool::Scale) {
                if display.guides && self.length_input.is_empty() && move_axis_guide.is_none() {
                    for guide in &edit.guides {
                        if let Some((a, b)) =
                            camera.segment(guide.origin, edit.anchor + edit.direction, size)
                        {
                            let (a, b) = (rect.min + pv(a), rect.min + pv(b));
                            let length = a.distance(b);
                            for step in 0..(length / 10.).ceil() as usize {
                                p.line_segment(
                                    [
                                        a.lerp(b, (step as f32 * 10. / length).min(1.)),
                                        a.lerp(b, ((step as f32 * 10. + 5.) / length).min(1.)),
                                    ],
                                    Stroke::new(1.5, self.axis_color(guide.axis)),
                                );
                            }
                            p.circle_stroke(a, 3., Stroke::new(1., self.axis_color(guide.axis)));
                        }
                    }
                }
                if move_axis_guide.is_none()
                    && let (Some(a), Some(b)) =
                        (screen(edit.anchor), screen(edit.anchor + edit.direction))
                {
                    p.line_segment(
                        [a, b],
                        Stroke::new(
                            1.5,
                            self.lock
                                .map(|axis| self.axis_color(axis))
                                .unwrap_or_else(|| self.inference_color()),
                        ),
                    );
                }
            }
        }
        self.paint_solid_tools(&p, rect);
        self.paint_construction_guides(&p, rect);
        self.paint_measurements(&p, rect);
        self.paint_scale_cage(&p, rect);
        self.paint_dimension_overlay(&p, rect);
        self.paint_volume_warning(ui.ctx(), &p, rect, colors.paper, colors.ink, cache_revision);
        if let Some(bounds) = selection_dimension_bounds {
            selection_dimensions::paint(&p, rect, &view, bounds, display.units, colors.ink);
        }
    }
    fn edit_context_bar(&mut self, ui: &mut egui::Ui) {
        let colors = Palette::for_ui(ui);
        let path = self.doc.model.edit_path();
        let mut destination = None;
        let key = "model-breadcrumb";
        let scroll = sidebar::restored_scroll_area(
            ui,
            key,
            egui::ScrollArea::horizontal()
                .id_salt(key)
                .auto_shrink([false, true])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden),
        )
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if path.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(tr!("app.model"))
                                .size(text_size::BODY)
                                .semibold(),
                        )
                        .selectable(false),
                    );
                    ui.text_label(RichText::new("/").color(colors.border));
                    ui.text_label(
                        RichText::new(tr!("app.no_group_open"))
                            .size(text_size::SECONDARY)
                            .color(colors.muted),
                    );
                } else {
                    ui.visuals_mut().hyperlink_color = colors.accent;
                    if ui.link(tr!("app.model")).clicked() {
                        destination = Some(None);
                    }
                    for id in &path {
                        ui.text_label(RichText::new("›").color(colors.muted));
                        let name = &self.doc.model.objects[id].name;
                        if Some(*id) == self.doc.model.edit_context {
                            ui.add(
                                egui::Label::new(RichText::new(name).semibold()).selectable(false),
                            );
                        } else if ui.link(name).clicked() {
                            destination = Some(Some(*id));
                        }
                    }
                }
            })
        });
        sidebar::remember_scroll(ui.ctx(), key, scroll.state.clamped_offset());
        if let Some(context) = destination {
            self.navigate_context(context, ui.ctx());
        }
    }
    fn snapping_menu_contents(&mut self, ui: &mut egui::Ui) {
        let edges_changed =
            Self::menu_checkbox(ui, &mut self.snap_to_edge, tr!("app.snap_to_edge"))
                .on_hover_text(tr!(
                    "app.snap_to_object_edges_including_their_endpoints_and"
                ))
                .changed();
        let faces_changed =
            Self::menu_checkbox(ui, &mut self.snap_to_face, tr!("app.snap_to_face"))
                .on_hover_text(tr!("app.snap_to_object_surfaces_independently_of_edge_and"))
                .changed();
        let face_centers_changed = Self::menu_checkbox(
            ui,
            &mut self.snap_to_face_center,
            tr!("app.snap_to_face_center"),
        )
        .on_hover_text(tr!("app.snap_to_the_area_center_of_a_visible"))
        .changed();
        let axes_changed =
            Self::menu_checkbox(ui, &mut self.doc.snap_to_axes, tr!("app.snap_to_axes"))
                .on_hover_text(tr!(
                    "app.automatically_align_drawing_with_the_red_green_and"
                ))
                .changed();
        let grid_changed = Self::menu_checkbox(ui, &mut self.snap_to_grid, tr!("app.snap_to_grid"))
            .on_hover_text(tr!("app.snap_points_and_moves_to_the_grid_spacing"))
            .changed();
        let measurements_changed = Self::menu_checkbox(
            ui,
            &mut self.snap_to_measurements,
            tr!("app.snap_to_measurements"),
        )
        .on_hover_text(tr!("app.snap_to_measurements_tooltip"))
        .changed();
        let guide_changed =
            Self::menu_checkbox(ui, &mut self.snap_to_guide, tr!("app.snap_to_guide"))
                .on_hover_text(tr!("app.snap_to_guide_tooltip"))
                .changed();
        ui.separator();
        let visible_changed = Self::menu_checkbox(
            ui,
            &mut self.snap_only_visible,
            tr!("app.snap_only_visible"),
        )
        .on_hover_text(tr!("app.snap_only_visible_tooltip"))
        .changed();
        if edges_changed || faces_changed || face_centers_changed || measurements_changed {
            self.sync_geometry_snapping();
        }
        if axes_changed
            || grid_changed
            || edges_changed
            || faces_changed
            || face_centers_changed
            || visible_changed
            || measurements_changed
            || guide_changed
        {
            self.drawing_reference = None;
            self.drawing_axis_guides.clear();
            self.snap = None;
            if axes_changed {
                self.changed(ui.ctx());
            }
            if self.tool == Tool::Scale || guide_changed {
                self.refresh_axis_lock(ui.ctx());
            }
        }
    }
    fn compass_center(&self) -> Option<Pos2> {
        let rect = self.viewport;
        if rect.width() < 90. * COMPASS_SCALE || rect.height() < 90. * COMPASS_SCALE {
            return None;
        }
        let mut center =
            rect.right_bottom() - egui::vec2(26. + COMPASS_RADIUS, 23. + COMPASS_RADIUS);
        if let Some(rail) = self.tool_rail_rect(rect)
            && rail.expand(8.).intersects(Rect::from_center_size(
                center,
                Vec2::splat(2. * COMPASS_RADIUS),
            ))
        {
            center.y = (rail.top() - COMPASS_RADIUS - 12.).max(rect.top() + COMPASS_RADIUS + 8.);
        }
        Some(center)
    }

    fn compass_contains(&self, pos: Pos2) -> bool {
        self.compass_center()
            .is_some_and(|center| center.distance(pos) <= COMPASS_RADIUS)
    }

    fn compass_axes(&self, center: Pos2) -> [(CompassAxis, Pos2); 6] {
        let camera = &self.doc.camera;
        // The camera's analytic basis also works at exact top and bottom views.
        let right = camera.right();
        let up = camera.up();
        let toward_eye = (camera.eye() - camera.target).normalize();
        let mut axes: [CompassAxis; 6] = std::array::from_fn(|index| CompassAxis {
            axis: [Axis::X, Axis::Y, Axis::Z][index % 3],
            negative: index >= 3,
        });
        axes.sort_by(|a, b| {
            a.direction()
                .dot(toward_eye)
                .total_cmp(&b.direction().dot(toward_eye))
        });
        axes.map(|axis| {
            let direction = axis.direction();
            let end = center
                + egui::vec2(
                    direction.dot(right) as f32 * 23. * COMPASS_SCALE,
                    -direction.dot(up) as f32 * 23. * COMPASS_SCALE,
                );
            (axis, end)
        })
    }

    fn paint_compass(&self, ui: &egui::Ui, response: &egui::Response) {
        let Some(center) = self.compass_center() else {
            return;
        };
        let p = ui.painter().with_clip_rect(self.viewport);
        let colors = Palette::for_ui(ui);
        let pointer = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|_| response.enabled() && response.contains_pointer());
        if pointer.is_some_and(|pos| self.compass_contains(pos)) {
            p.circle_filled(center, COMPASS_RADIUS, colors.paper.gamma_multiply(0.45));
        }
        if self.gesture.as_ref().is_some_and(|gesture| {
            matches!(gesture.kind, GestureKind::Compass { dragged: true, .. })
        }) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if pointer.is_some_and(|pos| self.compass_contains(pos)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        let axes = self.compass_axes(center);
        for (axis, end) in axes {
            if !axis.negative {
                p.line_segment(
                    [center, end],
                    Stroke::new(1.6 * COMPASS_SCALE, self.axis_color(axis.axis)),
                );
            }
        }
        for (axis, end) in axes {
            let color = self.axis_color(axis.axis);
            p.circle(
                end,
                COMPASS_TIP_RADIUS,
                if axis.negative {
                    color.gamma_multiply(0.2)
                } else {
                    color
                },
                if axis.negative {
                    Stroke::new(COMPASS_SCALE, color.gamma_multiply(0.7))
                } else {
                    Stroke::NONE
                },
            );
            if !axis.negative {
                p.text(
                    end,
                    Align2::CENTER_CENTER,
                    axis.label(),
                    FontId::proportional(9. * COMPASS_SCALE),
                    PAPER,
                );
            }
        }
    }

    fn viewport_panel(&mut self, ui: &mut egui::Ui) {
        let colors = Palette::for_ui(ui);
        let ctx = ui.ctx().clone();
        let [r, g, b] =
            crate::environment::for_theme(&self.doc.display, Appearance::for_ui(ui)).background;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::from_rgb(r, g, b)))
            .show(ui, |ui| {
                egui::Panel::top("view_options")
                    .exact_size(47.)
                    .frame(
                        egui::Frame::new()
                            .fill(colors.paper)
                            .inner_margin(egui::Margin::symmetric(18, 7)),
                    )
                    .show(ui, |ui| {
                        if self.design_exploded() || self.checking_design() {
                            ui.disable();
                        }
                        ui.horizontal_centered(|ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if Self::icon_button(
                                        ui,
                                        if self.inspector {
                                            "sidebar_open"
                                        } else {
                                            "sidebar_closed"
                                        },
                                        tr!("app.toggle_model_inspector_tab"),
                                        true,
                                        colors.muted,
                                    ) {
                                        self.inspector = !self.inspector;
                                        ctx.request_repaint();
                                    }
                                    ui.separator();
                                    self.viewport_menus(ui);
                                    if self.main_section != MainSection::Assembly {
                                        self.toolbar_precision(ui);
                                    }
                                    // Do not draw a breadcrumb over the first menu in a narrow viewport.
                                    if ui.available_width() >= 64. {
                                        ui.allocate_ui_with_layout(
                                            ui.available_size(),
                                            egui::Layout::left_to_right(egui::Align::Center),
                                            |ui| {
                                                self.edit_context_bar(ui);
                                            },
                                        );
                                    }
                                },
                            );
                        });
                    });
                if self.checking_design() {
                    self.check_canvas(ui);
                } else {
                    self.viewport_workspace(ui);
                }
            });
    }
    fn about_window(&mut self, ctx: &egui::Context) {
        let response = Modal::new("about_benchup", 408.).show(ctx, |modal| {
            modal.header(|ui| {
                let colors = Palette::for_ui(ui);
                ui.horizontal(|ui| {
                    let (logo, _) = ui.allocate_exact_size(egui::vec2(48., 48.), Sense::hover());
                    icons::logo(ui.painter(), logo);
                    ui.add_space(8.);
                    ui.vertical(|ui| {
                        ui.text_heading(tr!("app.about_benchup"));
                        ui.text_label(
                            RichText::new(tr!("app.version", env!("CARGO_PKG_VERSION")))
                                .color(colors.muted),
                        );
                    });
                });
            });
            modal.body(|ui| {
                let colors = Palette::for_ui(ui);
                ui.text_label(tr!("app.benchup_is_a_3d_modeling_app_for_turning"));
                ui.add_space(8.);
                ui.text_label(
                    RichText::new(if self.general_settings.autosave {
                        tr!("app.your_work_is_saved_automatically_on_this_device")
                    } else {
                        tr!("settings.autosave_off_hint")
                    })
                        .small()
                        .color(colors.muted),
                );
            });
            modal.footer(|ui| {
                if primary_button(ui, tr!("common.close"), true).clicked() {
                    ui.close();
                }
            });
        });
        if response.should_close() {
            self.about = false;
        }
    }

    fn switch_main_section(&mut self, section: MainSection, ctx: &egui::Context) {
        let carry = section == MainSection::Cnc
            && matches!(self.main_section, MainSection::Design | MainSection::CutList);
        if !self.switch_section_selection(section, carry, ctx) {
            return;
        }
        match section {
            MainSection::Joinery => self.resume_joinery_view(ctx),
            MainSection::Shaping => {
                if self.router.drill {
                    self.arm_drill();
                } else {
                    self.set_tool(if self.router.shaping_clean {
                        Tool::Clean
                    } else if self.router.shaping_orbit {
                        Tool::Orbit
                    } else {
                        Tool::Select
                    });
                }
                self.inspector = true;
            }
            _ => {}
        }
        ctx.request_repaint();
    }

    /// Explicit commands such as Duplicate need the source parts in the destination.
    fn switch_section_selection(
        &mut self,
        section: MainSection,
        carry_selection: bool,
        ctx: &egui::Context,
    ) -> bool {
        self.deferred_section = None;
        if section == self.main_section {
            return false;
        }
        if self.tool == Tool::Walk {
            self.exit_walk(ctx);
        }
        if self.design_exploded() {
            // Drop transient camera and geometry before handing off to another stage.
            // The Design preference stays intact for the return trip.
            self.finish_inspection(ctx);
        }
        let source = self.main_section;
        if source == MainSection::Design {
            self.close_constraint_sheet();
        }
        self.sync_section_state();
        if !self
            .doc
            .section_selections
            .contains_key(source.selection_key())
        {
            self.remember_section_selection();
        }
        self.component_library_open = false;
        self.main_section = section;
        if self.tool == Tool::Clean || (source == MainSection::Shaping && self.router.drill) {
            self.tool = Tool::Select;
        }
        self.section_selection_dirty = true;
        self.outliner_anchor = None;
        self.selection_click = None;
        self.hover = None;
        self.snap = None;
        self.view_transition = None;
        self.touch_zoom = Default::default();
        self.trackpad_swipe = None;
        self.space_mouse.pivot = None;
        self.space_mouse.last_time = None;
        self.drawing_orbit_down = false;
        self.drawing_orbit_pivot = None;
        self.setting_orbit_focus = false;
        self.gesture = None;
        self.document_model_frame = None;
        // On first entry, start with the parts selected in Design.
        let initial_part_scope = source == MainSection::Design
            && matches!(section, MainSection::CutList | MainSection::Assembly);
        if carry_selection || !self.restore_section_selection() {
            if carry_selection || initial_part_scope {
                // The inspector's hidden selection belongs to the source section.
                let saved = &self.doc.section_selections[source.selection_key()];
                self.selected
                    .retain(|id| !saved.hidden_in_inspector.contains(id));
            } else {
                self.selected.clear();
                self.doc.model.edit_context = None;
            }
        }
        if source == MainSection::Joinery || section == MainSection::Joinery {
            self.joinery_dialog = Default::default();
        }
        self.prune_design_machining_selection(ctx);
        self.restore_section_view();
        true
    }

    fn remember_section_selection(&mut self) {
        let saved = self
            .doc
            .section_selections
            .entry(self.main_section.selection_key().into())
            .or_default();
        saved.selected.clone_from(&self.doc.selection);
        saved.context = self.doc.selection_context;
    }

    fn saved_section_view(&self, section: MainSection) -> Option<&SectionView> {
        self.doc
            .section_selections
            .get(section.selection_key())?
            .view
            .as_ref()
            .filter(|view| view.camera.valid() && view.orbit_focus.is_none_or(|p| p.is_finite()))
    }

    fn design_view_defaults(&self) -> Option<&SectionView> {
        if self.main_section == MainSection::Design {
            None
        } else {
            self.saved_section_view(MainSection::Design)
        }
    }

    fn sync_section_view(&mut self) -> bool {
        if self.project.start_open
            || self.storage_recovery
            || !self.main_section.has_viewport()
        {
            return false;
        }
        let view = SectionView::capture(&self.doc, self.orbit_origin);
        let key = self.main_section.selection_key();
        if self.saved_section_view(self.main_section) == Some(&view) {
            return false;
        }
        let saved = self
            .doc
            .section_selections
            .entry(key.into())
            .or_insert_with(|| benchup_core::document::SectionSelection {
                selected: self.doc.selection.clone(),
                context: self.doc.selection_context,
                ..Default::default()
            });
        saved.view = Some(view);
        true
    }

    fn restore_section_view(&mut self) {
        if !self.main_section.has_viewport() {
            return;
        }
        // A project can open directly in Joinery. Keep its original framing
        // as the starting point for unvisited stages before focusing a joint.
        if self.main_section != MainSection::Design
            && self.saved_section_view(MainSection::Design).is_none()
        {
            let view = SectionView::capture(&self.doc, self.orbit_origin);
            self.doc
                .section_selections
                .entry(MainSection::Design.selection_key().into())
                .or_default()
                .view = Some(view);
        }
        if let Some(view) = self
            .saved_section_view(self.main_section)
            .or_else(|| self.saved_section_view(MainSection::Design))
            .cloned()
        {
            view.restore_display(&mut self.doc.display);
            self.doc.camera = view.camera;
            self.doc.orbit_focus = view.orbit_focus;
            self.orbit_origin = view.orbit_origin;
        }
    }

    fn sync_section_state(&mut self) -> bool {
        let selection_changed = self.sync_selection();
        self.sync_section_view() || selection_changed
    }

    fn restore_initial_section_selection(&mut self) {
        // Resolve the destination before applying the new project's saved selection.
        if self.doc.model.objects.is_empty() && MainSection::PLANNING.contains(&self.main_section) {
            self.deferred_section = Some(self.main_section);
            self.main_section = MainSection::Design;
        }
        self.section_selection_dirty = false;
        // Legacy projects store only the active selection, with no section keys.
        if (self.main_section == MainSection::Estimate || !self.doc.section_selections.is_empty())
            && !self.restore_section_selection()
        {
            self.doc.selection.clear();
            self.doc.selection_context = None;
            self.doc.model.edit_context = None;
            self.selected.clear();
        }
        self.prune_inspector_hidden_selections();
        self.restore_section_view();
    }

    fn restore_section_selection(&mut self) -> bool {
        // Estimates cover the whole project now that it has no Parts picker.
        if self.main_section == MainSection::Estimate {
            self.doc.selection.clear();
            self.doc.selection_context = None;
            self.doc.model.edit_context = None;
            self.selected.clear();
            return true;
        }
        let Some(saved) = self
            .doc
            .section_selections
            .get(self.main_section.selection_key())
        else {
            return false;
        };
        self.doc.selection.clone_from(&saved.selected);
        self.doc.selection_context = saved.context;
        self.selected = Self::restore_selection(&mut self.doc, Some(self.main_section));
        true
    }

    fn restore_document_selection(doc: &mut Document) -> BTreeSet<u64> {
        Self::restore_selection(doc, None)
    }

    fn restore_selection(doc: &mut Document, section: Option<MainSection>) -> BTreeSet<u64> {
        doc.selection_context = doc.selection_context.filter(|id| {
            doc.model.objects.contains_key(id)
                && !doc.model.is_locked(*id)
                && !doc.model.is_hidden(*id)
        });
        doc.model.edit_context = doc.selection_context;
        let kept = section
            .and_then(|section| doc.section_selections.get(section.selection_key()))
            .map(|saved| &saved.hidden_in_inspector);
        doc.selection
            .retain(|id| Self::selection_can_restore(&doc.model, *id, kept, section));
        doc.selection.clone()
    }

    fn inspector_hidden_part(model: &Model, id: u64) -> bool {
        model.hidden.contains(&id)
            && model.objects.contains_key(&id)
            && !model.is_tag_hidden(id)
            && model
                .parent(id)
                .is_none_or(|parent| !model.is_entity_hidden(parent))
    }

    fn selection_can_restore(
        model: &Model,
        id: u64,
        kept: Option<&BTreeSet<u64>>,
        section: Option<MainSection>,
    ) -> bool {
        let in_context = if section == Some(MainSection::Joinery) {
            model.connection_member_in_context(id)
        } else {
            model.entity_in_context(id) == Some(id)
        };
        in_context
            && (!model.is_hidden(id)
                || kept.is_some_and(|ids| ids.contains(&id))
                    && Self::inspector_hidden_part(model, id))
    }

    fn prune_inspector_hidden_selections(&mut self) {
        let model = &self.doc.model;
        let active = self.main_section.selection_key();
        for (key, saved) in &mut self.doc.section_selections {
            let context = if key == active {
                model.edit_context
            } else {
                saved.context
            };
            let count = saved.hidden_in_inspector.len();
            saved.hidden_in_inspector.retain(|&id| {
                Self::inspector_hidden_part(model, id) && model.parent(id) == context
            });
            self.section_selection_dirty |= count != saved.hidden_in_inspector.len();
        }
    }

    /// Keep project-specific selection out of the reusable inspector preferences.
    fn sync_selection(&mut self) -> bool {
        if self.main_section != MainSection::Design
            || self.pending_relation.and_then(|pick| pick.source)
                .is_some_and(|id| self.doc.model.relation_entity(id).is_none())
        {
            self.pending_relation = None;
        }
        if self.picked_part_primitive.is_some_and(|(owner,_)|self.selected.len()!=1 || !self.selected.contains(&owner)) {
            self.picked_part_primitive = None;
        }
        if self.constraint_point.is_some_and(|(owner, _)| self.selected.len() != 1 || !self.selected.contains(&owner)) {
            self.constraint_point = None;
        }
        let key = self.main_section.selection_key();
        if let Some(saved) = self.doc.section_selections.get_mut(key) {
            let count = saved.hidden_in_inspector.len();
            saved
                .hidden_in_inspector
                .retain(|id| self.selected.contains(id));
            self.section_selection_dirty |= count != saved.hidden_in_inspector.len();
        }
        let desired = self
            .shared_selection_to_remember()
            .unwrap_or(&self.selected);
        if !self.section_selection_dirty
            && self.doc.selection == *desired
            && self.doc.selection_context == self.doc.model.edit_context
        {
            return false;
        }
        let kept = self
            .doc
            .section_selections
            .get(key)
            .map(|saved| &saved.hidden_in_inspector);
        let selection: BTreeSet<_> = desired
            .iter()
            .copied()
            .filter(|id| {
                Self::selection_can_restore(&self.doc.model, *id, kept, Some(self.main_section))
            })
            .collect();
        let changed = self.section_selection_dirty
            || self.doc.selection != selection
            || self.doc.selection_context != self.doc.model.edit_context;
        self.doc.selection = selection;
        self.doc.selection_context = self.doc.model.edit_context;
        self.section_selection_dirty = false;
        if changed && !self.doc.section_selections.is_empty() {
            self.remember_section_selection();
        }
        changed
    }

    fn persist_edit(&mut self) {
        self.sync_section_state();
        if !self.general_settings.autosave {
            return;
        }
        match storage::save_edits(&self.doc) {
            Ok(()) => {
                self.dirty_since = None;
                self.camera_unsaved = false;
                if !storage::is_pending() {
                    self.save_error = None;
                    self.storage_recovery = false;
                }
            }
            Err(error) => {
                self.save_error = Some(error);
                self.dirty_since = None;
            }
        }
    }
    fn persist(&mut self) {
        if !self.general_settings.autosave {
            return;
        }
        self.sync_section_state();
        match storage::save(&self.doc) {
            Ok(()) => {
                self.dirty_since = None;
                self.camera_unsaved = false;
                if !storage::is_pending() {
                    self.save_error = None;
                    self.storage_recovery = false;
                }
            }
            Err(e) => {
                self.save_error = Some(e);
                self.dirty_since = None;
            }
        }
    }
}
impl eframe::App for BenchUpApp {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // The root UI snapshots the active style at the start of a frame.
        if let Some(theme) = self.pending_theme.take() {
            ctx.set_theme(theme);
        }
        crate::theme::set_color_themes(ctx, self.general_settings.color_themes());
        if self.main_section.has_viewport() {
            self.space_mouse.filter_input(raw_input);
        }
        // On macOS Ctrl is distinct from Command. Keep drill wheel events out
        // of egui's smoothed scroll stream, including its tail after Ctrl is released.
        if self.drilling() {
            for event in &mut raw_input.events {
                if let egui::Event::MouseWheel {
                    modifiers,
                    source: egui::MouseWheelSource::Wheel | egui::MouseWheelSource::Unknown,
                    ..
                } = event
                    && modifiers.ctrl
                {
                    modifiers.command = true;
                }
            }
        }
    }

    /// Runs before `ui` every frame, and also while the window is minimized
    /// or the browser tab hidden, when `ui` does not run.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        benchup_core::i18n::set_language(&self.general_settings.language);
        // Agent calls must be answered even when BenchUp is not on screen.
        self.poll_agent_link(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        benchup_core::i18n::set_language(&self.general_settings.language);
        self.ui_frame = Some(ctx.cumulative_frame_nr());
        #[cfg(target_arch = "wasm32")]
        web_viewport_benchmark::tick(self, &ctx);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(mut benchmark) = self.viewport_benchmark.take() {
            benchmark.tick(self, &ctx, frame);
            self.viewport_benchmark = Some(benchmark);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _profile = viewport_benchmark::scope("ui");
        // Rebuilt by hovered sidebar rows each frame.
        self.outliner_hover.clear();
        self.history_preview = None;
        self.account.poll(&ctx);
        self.poll_drawing_export(&ctx);
        self.poll_project(&ctx);
        #[cfg(not(target_arch = "wasm32"))]
        self.poll_external_file(&ctx);
        #[cfg(target_os = "macos")]
        ctx.request_repaint_after(Duration::from_millis(500));
        #[cfg(not(target_arch = "wasm32"))]
        if !self.project.blocked() {
            if let Some(path) = crate::desktop_files::next_open() {
                self.request_project(projects::Action::OpenPath(path), &ctx);
            }
        }
        self.poll_reference_image(&ctx);
        self.poll_sharing(&ctx);
        self.sharing_before_frame(&ctx);
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.updates.poll(&ctx);
            if self.updates.restarting {
                ui.disable();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }
        self.sync_material_tools();
        self.prune_design_machining_selection(&ctx);
        self.keyboard(&ctx);
        if self.project.blocked() || self.screenshot.open {
            let opacity = ui.opacity();
            ui.disable();
            ui.set_opacity(opacity);
        }
        self.top_bar(ui);
        if let Some(theme) = self.pending_theme
            && let Some(storage) = frame.storage_mut()
        {
            save_preference(theme.into(), storage);
        }
        let inspector_order_before = self.inspector_order;
        if !self.project.start_open && !self.design_exploded() {
            self.space_mouse_navigation(&ctx);
        }
        if self.main_section != MainSection::CutList {
            self.project.cut_scope = None;
            self.project.cut_list = Default::default();
        }
        match self.main_section {
            _ if self.project.start_open => self.project_start(ui),
            MainSection::Design if self.checks.options.active => self.design_checks(ui),
            MainSection::Design if self.design_exploded() => {
                self.inspector_panel(ui);
                self.viewport_panel(ui);
            }
            MainSection::Design | MainSection::Joinery | MainSection::Shaping => {
                self.prepare_image_adjustment(&ctx);
                if self.main_section == MainSection::Joinery {
                    self.joinery_stage_sidebars(ui);
                } else if self.main_section == MainSection::Shaping {
                    self.shaping_stage_sidebars(ui);
                } else {
                    self.inspector_panel(ui);
                }
                self.finish_image_adjustment(&ctx);
                self.viewport_panel(ui);
                if let Some(action) = self.pending_viewport_action.take() {
                    self.context_action(&ctx, action);
                }
                self.connection_sidebar_selection(&ctx);
            }
            MainSection::CutList => self.cut_list_stage(ui),
            MainSection::Cnc => self.cnc_stage(ui),
            MainSection::Assembly => self.assembly_stage(ui),
            MainSection::Drawings => self.drawings_stage(ui),
            MainSection::Plan => self.plan_stage(ui),
            MainSection::Estimate => self.estimate_stage(ui),
        }
        self.profile_library_window(&ctx);
        self.object_creation_window(&ctx);
        self.knekt_window(&ctx);
        self.rename_object_window(&ctx);
        self.text_editor_window(&ctx);
        if self.help {
            self.help_window(&ctx);
        }
        if self.settings_open {
            self.settings_window(&ctx);
        }
        self.account.show(&ctx);
        self.share_dialog(&ctx);
        self.agent_access_window(&ctx);
        self.agent_refresh_window(&ctx);
        // Opened from Settings in any section; show it after Settings so the
        // confirmation is the topmost modal and receives input.
        self.material_confirmation_window(&ctx);
        if self.about {
            self.about_window(&ctx);
        }
        crate::system_info::show(&ctx, frame);
        self.sync_stock_materials(&ctx);
        self.release_notes.show(&ctx);
        #[cfg(not(target_arch = "wasm32"))]
        self.update_window(&ctx);
        self.export_scale_window(&ctx);
        self.face_svg_window(&ctx);
        self.project_dialogs(&ctx);
        self.screenshot_dialog(&ctx);
        self.sync_walk_cursor(&ctx);
        #[cfg(not(target_arch = "wasm32"))]
        Self::window_resize_handles(ui);
        self.sharing_after_frame(&ctx);
        self.persist_inspector_changes(
            &ctx,
            frame.storage_mut(),
            inspector_order_before != self.inspector_order,
        );
        #[cfg(target_arch = "wasm32")]
        if self.project.start_open {
            set_browser_title(tr!("start.brand"));
        } else {
            set_browser_title(&tr!("app.benchup", self.doc.name));
        }
        if self.general_settings.autosave
            && let Some(since) = self.dirty_since
        {
            let now = ctx.input(|i| i.time);
            if now - since >= 0.5 {
                self.persist();
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_millis(550));
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            if let Some(result) = storage::poll_save() {
                match result {
                    Ok(()) => {
                        self.save_error = None;
                        self.storage_recovery = false;
                    }
                    Err(error) => {
                        self.save_error = Some(error);
                    }
                }
                ctx.request_repaint();
            }
            if storage::is_pending() {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
        }
        // Held V owns the viewport cursor after overlays and window controls
        // have chosen their hover cursors.
        if self.orbit_key_down
            && self.drawing_orbit_down
            && ui.is_enabled()
            && ctx.memory(|memory| memory.top_modal_layer().is_none())
            && let Some(pos) = ctx.input(|input| input.pointer.hover_pos())
            && self.viewport.contains(pos)
        {
            Self::paint_cursor_icon(&ctx, icons::CursorGlyph::Tool(Tool::Orbit), pos, Vec2::ZERO, Vec2::ZERO);
        }
        self.ui_frame = None;
    }
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.save_inspector_preferences(storage);
        if self.sync_section_state() || self.dirty_since.is_some() || self.camera_unsaved {
            self.persist();
        }
    }
    fn on_exit(&mut self) {
        if self.sync_section_state() || self.dirty_since.is_some() || self.camera_unsaved {
            self.persist();
        }
        let ctx = egui::Context::default();
        self.release_shared_selection(&ctx);
        #[cfg(not(target_arch = "wasm32"))]
        if self.updates.ready()
            && !self.updates.restarting
            && self.general_settings.autosave
            && self.save_error.is_none()
            && !self.storage_recovery
        {
            // Preserve the file association when the pending update installs on
            // next launch, just as for the explicit Restart now action.
            if let Err(error) = crate::updates::Resume::save(
                &self.doc,
                self.project.path.clone(),
                self.project.modified,
            ) {
                eprintln!("Could not save update resume information: {error}");
            }
        }
    }
    fn persist_egui_memory(&self) -> bool {
        false
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "app_tests.rs"]
mod tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "project_tests.rs"]
mod project_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "tool_rail_tests.rs"]
mod tool_rail_tests;
