//! One family of outline icons on a 24-unit grid, drawn with a single stroke.
//!
//! The paths come from `prototypes/ui/shared/icons.js`. Icons the prototype
//! does not have follow the same grid, stroke and level of detail.
use benchup_core::Tool;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use kurbo::{BezPath, PathEl};

const GRID: f32 = 24.;
const STROKE: f32 = 1.6;
/// A fingertip touching a moving part. Shared by the Assembly rail and cursor.
pub(crate) const INTERACT: &str = "M8 14V6a1.5 1.5 0 0 1 3 0v5-1a1.5 1.5 0 0 1 3 0v2-1a1.5 1.5 0 0 1 3 0v2-1a1.5 1.5 0 0 1 3 0v3c0 4-2 7-6 7h-1c-2 0-3.5-.6-5-2.5L3.7 14a1.6 1.6 0 0 1 2.4-2.1L8 14zM5 7a4.6 4.6 0 1 1 9-1";
/// The Advanced group of the toolbar.
pub(crate) const LAYERS: &str = "M12 3l9 5-9 5-9-5zM3 13l9 5 9-5";

/// SVG path of a tool, or `None` when it keeps a drawing of its own.
pub(crate) fn tool(tool: Tool) -> Option<&'static str> {
    Some(match tool {
        Tool::Select => "M6 4l12 7-5.5 1.5L10 18z",
        Tool::Line => "M4 20l4-1 11-11-3-3L5 16zM14 6l3 3",
        Tool::Rectangle => {
            "M5 6h14a1 1 0 0 1 1 1v10a1 1 0 0 1 -1 1h-14a1 1 0 0 1 -1 -1v-10a1 1 0 0 1 1 -1z"
        }
        Tool::Image => {
            "M5 5h14a1 1 0 0 1 1 1v12a1 1 0 0 1 -1 1h-14a1 1 0 0 1 -1 -1v-12a1 1 0 0 1 1 -1zM4 16l4.5-4.5 4 4 2.5-2.5 5 5M14.2 9a1.3 1.3 0 1 0 2.6 0a1.3 1.3 0 1 0 -2.6 0z"
        }
        Tool::Circle => "M4 12a8 8 0 1 0 16 0a8 8 0 1 0 -16 0z",
        Tool::Polygon => "M7.5 4.2h9L21 12l-4.5 7.8h-9L3 12z",
        Tool::Freehand => "M3 15c2-9 5-9 7-3s5 6 7 0 2.5-4 4-5",
        Tool::Arc => {
            "M4 15.8a8 8 0 0 1 16 0M2.8 17a1.2 1.2 0 1 0 2.4 0a1.2 1.2 0 1 0 -2.4 0zM18.8 17a1.2 1.2 0 1 0 2.4 0a1.2 1.2 0 1 0 -2.4 0z"
        }
        Tool::PushPull => "M4 17l8 4 8-4-8-4zM12 13V3M8.5 6.5L12 3l3.5 3.5",
        Tool::Flip => "M12 3v2M12 7v2M12 11v2M12 15v2M12 19v2M9 7L4 17h5zM15 7l5 10h-5z",
        Tool::OuterShell => {
            "M4 4h11v5h5v11H9v-5H4zM9 13v-1M9 10.5V9h1.5M12 9h1M15 11v1M15 13.5V15h-1.5M12 15h-1"
        }
        Tool::Union => "M4 4h11v5h5v11H9v-5H4zM12 9.5v5M9.5 12h5",
        Tool::Intersect => "M4 4h11v11h-11zM9 9h11v11h-11zM9 12l3-3M9 15l6-6M12 15l3-3",
        Tool::Trim => "M9 15H4V4h11v5M9 9h11v11h-11z",
        Tool::Split => "M3 3h10v4H7v6H3zM9.5 9.5h5v5h-5zM21 21H11v-4h6v-6h4z",
        Tool::Scale => "M4 10h10v10h-10zM14 4h6v6M20 4l-8 8",
        Tool::Offset => {
            "M4.5 3.5h15a1 1 0 0 1 1 1v15a1 1 0 0 1 -1 1h-15a1 1 0 0 1 -1 -1v-15a1 1 0 0 1 1 -1zM8.5 8.5h7v7h-7z"
        }
        Tool::Move => "M12 3v18M3 12h18M9 6l3-3 3 3M9 18l3 3 3-3M6 9l-3 3 3 3M18 9l3 3-3 3",
        Tool::Rotate => "M20 12a8 8 0 1 1-2.3-5.7M20 4v4h-4",
        Tool::Paint => {
            "M11 4l8 8-7 7a2 2 0 0 1-2.8 0L4 13.8a2 2 0 0 1 0-2.8zM8 7L5.5 4.5M3.6 12H19M20.7 15s1.7 2.2 1.7 3.4a1.7 1.7 0 0 1-3.4 0c0-1.2 1.7-3.4 1.7-3.4z"
        }
        Tool::TapeMeasure => "M3 16L16 3l5 5L8 21zM7 12l2 2M10 9l2 2M13 6l2 2",
        Tool::Lath => "M3 18C7 6 17 6 21 18M3 18h18M12 9v9",
        Tool::Square => "M7 3h4v13H7zM3 16h18v4H3zM9 7h2M9 11h2",
        Tool::Compass => "M12 2v3M10 7a2 2 0 1 0 4 0a2 2 0 1 0 -4 0zM11 9L6 21M13 9l5 12M8 16q4 2.5 8 0",
        Tool::Chain => "M4 20C6 0 18 0 20 20M2 20h20M12 9v3M12 15v2",
        Tool::Protractor => {
            "M3 17a9 9 0 0 1 18 0zM12 8v2.5M5.6 10.6l1.8 1.8M18.4 10.6l-1.8 1.8M9.5 17a2.5 2.5 0 0 1 5 0"
        }
        Tool::Dimensions => "M4 5v14M20 5v14M4 12h16M7 9l-3 3 3 3M17 9l3 3-3 3",
        Tool::Text => "M10 4h11M15.5 4v12M13 16h5M3 20l7-7M3 15v5h5",
        Tool::Erase => "M8 20h12M5 15l9-9 5 5-9 9H8zM9.5 10.5l5 5",
        Tool::Orbit => "M3 12a9 4 0 1 0 18 0a9 4 0 1 0 -18 0zM9.5 12a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0z",
        Tool::GrainDirection => {
            "M4 7c4-2 6 2 10 0s4-1 6 0M4 12c4-2 6 2 10 0s4-1 6 0M4 17c4-2 6 2 10 0s4-1 6 0"
        }
        Tool::Walk => {
            "M11 4a2 2 0 1 0 4 0a2 2 0 1 0 -4 0zM10 21l2-6 3 3v3M9 11l3-3 3 3 3 1M12 8l-1 5"
        }
        Tool::WoodGlue => {
            "M12 3s4 4.2 4 7a4 4 0 0 1-8 0c0-2.8 4-7 4-7zM3 20l3-3 3 3 3-3 3 3 3-3 3 3"
        }
        Tool::Router => "M10 3h4v8h-4zM7 11h10v3l-3 4h-4l-3-4zM13.5 11l-2.5 7M12 18v3M9.5 21h5",
        Tool::Clean => {
            "M6 20h9M3.5 15.5l7-7 4.5 4.5-7 7H6zM18 3l1 2.5 2.5 1-2.5 1L18 10l-1-2.5-2.5-1 2.5-1z"
        }
        // A stock plank with grain, drawn next to the tool art.
        Tool::Sketch => return None,
    })
}

/// SVG path of a named icon, or `None` for window buttons and icons whose fill
/// carries a meaning, such as a warning or an open sidebar.
pub(crate) fn line(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "cnc_trim" => "M6 3v15h15M3 6h15v15",
        "cnc_minus" => "M5 12h14",
        "cnc_plus" => "M5 12h14M12 5v14",
        "cnc_check" => "M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0M8 12l3 3 5-6",
        "cnc_select" => return tool(Tool::Select),
        "flip" => return tool(Tool::Flip),
        "cnc_hand" => "M7 12V5a1.5 1.5 0 0 1 3 0v6M10 6V3a1.5 1.5 0 0 1 3 0v8M13 6V4a1.5 1.5 0 0 1 3 0v7M16 8V7a1.5 1.5 0 0 1 3 0v7q0 8-7 8-4 0-6-3l-4-7q0-3 3-1l2 2",
        "cnc_rotate" => "M21 4v6h-6M21 10a9 9 0 1 0 -1 7",
        "cut_list" => {
            "M4 4h16a1 1 0 0 1 1 1v14a1 1 0 0 1 -1 1h-16a1 1 0 0 1 -1 -1v-14a1 1 0 0 1 1 -1zM3 9h18M9 9v11"
        }
        "receipt" => "M6 3h12v18l-3-2-3 2-3-2-3 2zM9 8h6M9 12h6M9 16h3",
        "plan_list" => "M5 7h14M5 12h14M5 17h9",
        "printer" => "M6 9V3h12v6M6 18H4v-7h16v7h-2M6 14h12v7h-12z",
        "router" => "M10 3h4v8h-4zM7 11h10v3l-3 4h-4l-3-4zM13.5 11l-2.5 7M12 18v3M9.5 21h5",
        "clean_aligned" => {
            "M2.4 18a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0 -3.2 0zM10.4 18a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0 -3.2 0zM18.4 18a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0 -3.2 0zM5.6 18h4.8M13.6 18h4.8M12 3l1.3 3.7L17 8l-3.7 1.3L12 13l-1.3-3.7L7 8l3.7-1.3z"
        }
        "new" => "M14 3H6v18h12V7zM14 3v4h4M12 11v6M9 14h6",
        "open" => "M3 19V5h6l2 3h8v3M3 19l3-8h16l-3 8z",
        "save" => "M4 4h13l3 3v13H4zM8 4v5h7V4M7 20v-6h10v6",
        "import" => "M12 4v11M8 11l4 4 4-4M4 16v4h16v-4",
        "export" => "M12 15V4M8 8l4-4 4 4M4 16v4h16v-4",
        "cut" => {
            "M4 18a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0zM15 18a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0zM8 16l9-12M16 16L7 4"
        }
        // The outline of `group_filled`, which is painted under it.
        "group" => "M2.4 4.8h6l2.4 3.6h10.8v10.8H2.4z",
        "wood_glue" => tool(Tool::WoodGlue)?,
        "copy" => {
            "M10 8h8a2 2 0 0 1 2 2v8a2 2 0 0 1 -2 2h-8a2 2 0 0 1 -2 -2v-8a2 2 0 0 1 2 -2zM16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3"
        }
        "duplicate" => {
            "M10 8h8a2 2 0 0 1 2 2v8a2 2 0 0 1 -2 2h-8a2 2 0 0 1 -2 -2v-8a2 2 0 0 1 2 -2zM16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3M14 11v6M11 14h6"
        }
        "paste" => {
            "M9 5H5v16h14V5h-4M10 3h4a1 1 0 0 1 1 1v2a1 1 0 0 1 -1 1h-4a1 1 0 0 1 -1 -1v-2a1 1 0 0 1 1 -1zM9 12h6M9 16h4"
        }
        "delete" => "M4 7h16M9 7V4h6v3M6 7l1 14h10l1-14M10 11v6M14 11v6",
        "rename" => "M4 20l4-1 11-11-3-3L5 16zM14 6l3 3",
        "lock" => {
            "M7 11h10a2 2 0 0 1 2 2v6a2 2 0 0 1 -2 2h-10a2 2 0 0 1 -2 -2v-6a2 2 0 0 1 2 -2zM8 11V7a4 4 0 0 1 8 0v4"
        }
        "unlock" => {
            "M7 11h10a2 2 0 0 1 2 2v6a2 2 0 0 1 -2 2h-10a2 2 0 0 1 -2 -2v-6a2 2 0 0 1 2 -2zM8 11V7a4 4 0 0 1 7.6-1.7"
        }
        "screenshot" | "view" | "view_camera" => {
            "M4 7h4l2-3h4l2 3h4v13H4zM8.5 13a3.5 3.5 0 1 0 7 0a3.5 3.5 0 1 0 -7 0z"
        }
        "share" => {
            "M15.5 5a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0zM3.5 12a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0zM15.5 19a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0zM8.2 10.7l7.6-4.4M8.2 13.3l7.6 4.4"
        }
        "info" | "entity_info" => {
            "M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0zM12 11v5M11.6 7.8a0.4 0.4 0 1 0 0.8 0a0.4 0.4 0 1 0 -0.8 0z"
        }
        "connections/fasteners" => "M7 3h10l-2.5 4h-5zM9.5 7v9.5L12 21l2.5-4.5V7M8 12l8-2.5M8 16l8-2.5",
        "connections/wood_joinery" => "M3 6h18v12H3zM10 6v3.5h5v5h-5V18",
        "fullscreen" => "M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5",
        "exit_fullscreen" => "M9 4v5H4M20 9h-5V4M15 20v-5h5M4 15h5v5",
        "suggest_feature" => "M9 17h6M10 21h4M9 17c0-2-3-3.5-3-7a6 6 0 0 1 12 0c0 3.5-3 5-3 7",
        "export_pdf" => "M5 3h14v18H5zM8.5 8h7M8.5 12h7M8.5 16h4",
        "settings" => {
            "M18.39 10.37L20.87 10.48L20.87 13.52L18.39 13.63L17.68 15.37L19.35 17.2L17.2 19.35L15.37 17.68L13.63 18.39L13.52 20.87L10.48 20.87L10.37 18.39L8.63 17.68L6.8 19.35L4.65 17.2L6.32 15.37L5.61 13.63L3.13 13.52L3.13 10.48L5.61 10.37L6.32 8.63L4.65 6.8L6.8 4.65L8.63 6.32L10.37 5.61L10.48 3.13L13.52 3.13L13.63 5.61L15.37 6.32L17.2 4.65L19.35 6.8L17.68 8.63zM9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0z"
        }
        "settings_general" => {
            "M3 6h4m4 0h10M3 12h11m4 0h3M3 18h6m4 0h8M7 4v4h4V4zM14 10v4h4v-4zM9 16v4h4v-4z"
        }
        "settings_mouse" => "M5 9a7 7 0 0 1 14 0v6a7 7 0 0 1-14 0zM12 6v4",
        "settings_monitor" => "M3 4h18v13H3zM12 17v4M8 21h8",
        "settings_cube" => "M12 2l9 5v10l-9 5-9-5V7zM3 7l9 5 9-5M12 12v10",
        "settings_plug" => "M8 8V3M16 8V3M5 8h14M6 8v3a6 6 0 0 0 12 0V8M12 17v4",
        "settings_tools" => "M4 6l4-4 8 3 5 5-4 4-5-5zM10 9l3 3-9 9-3-3z",
        "settings_brush" => "M8 13L18 3a2 2 0 0 1 3 3L11 16zM8 13c-6-1-3 5-6 7 4 2 10 1 9-4z",
        "settings_palette" => {
            "M12 3a9 9 0 0 0 0 18c4 0-1-6 4-6 9 0 5-12-4-12zM7 11h1M10 7h1M15 8h1M7 15h1"
        }
        "settings_language" => "M2 6h13M8 3v3M5 9l7 8M12 6c0 4-5 10-9 12M12 21l5-12 5 12M14 17h6",
        "settings_saved" => "M3 12a9 9 0 1 0 18 0a9 9 0 1 0-18 0M8 12l3 3 5-6",
        "settings_hardware" => {
            "M10 4L3 3v18l7-1M14 4l7-1v18l-7-1M10 2h4v20h-4zM10 9h4M10 15h4M6.5 8v.5M6.5 15.5v.5M17.5 8v.5M17.5 15.5v.5"
        }
        "settings_stock" | "settings/stock/wood" | "materials" => {
            "M4 5h16a1 1 0 0 1 1 1v2a1 1 0 0 1 -1 1h-16a1 1 0 0 1 -1 -1v-2a1 1 0 0 1 1 -1zM4 10h16a1 1 0 0 1 1 1v2a1 1 0 0 1 -1 1h-16a1 1 0 0 1 -1 -1v-2a1 1 0 0 1 1 -1zM4 15h10a1 1 0 0 1 1 1v2a1 1 0 0 1 -1 1h-10a1 1 0 0 1 -1 -1v-2a1 1 0 0 1 1 -1z"
        }
        "material_drop" => "M12 3s6 6.5 6 11a6 6 0 0 1-12 0c0-4.5 6-11 6-11z",
        "settings_colors" | "entity_appearance" => {
            "M5 19V6.5M5 19h12.5M5 19l7.5-7.5M3.5 5a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0 -3 0zM17.5 19a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0 -3 0zM12.1 10.4a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0 -3 0z"
        }
        "account" => "M8 8a4 4 0 1 0 8 0a4 4 0 1 0 -8 0zM4 21c0-4.5 3.5-7 8-7s8 2.5 8 7",
        "diagnostics" => "M3 12h4l3-8 4 16 3-8h4",
        "settings_navigation" => {
            "M9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0zM12 3v3M12 18v3M3 12h3M18 12h3M10 5l2-2 2 2M10 19l2 2 2-2M5 10l-2 2 2 2M19 10l2 2-2 2"
        }
        "settings_shortcuts" => {
            "M5 6h14a2 2 0 0 1 2 2v8a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-8a2 2 0 0 1 2 -2zM6.7 10a0.3 0.3 0 1 0 0.6 0a0.3 0.3 0 1 0 -0.6 0zM10 10a0.3 0.3 0 1 0 0.6 0a0.3 0.3 0 1 0 -0.6 0zM13.4 10a0.3 0.3 0 1 0 0.6 0a0.3 0.3 0 1 0 -0.6 0zM16.7 10a0.3 0.3 0 1 0 0.6 0a0.3 0.3 0 1 0 -0.6 0zM8 14.5h8"
        }
        "grid" => {
            "M5 4h14a1 1 0 0 1 1 1v14a1 1 0 0 1 -1 1h-14a1 1 0 0 1 -1 -1v-14a1 1 0 0 1 1 -1zM12 4v16M4 12h16"
        }
        "search" => "M5 11a6 6 0 1 0 12 0a6 6 0 1 0 -12 0zM20 20l-4.5-4.5",
        "magnet" => "M6 3v8a6 6 0 0 0 12 0V3h-4v8a2 2 0 0 1-4 0V3zM6 7h4M14 7h4",
        "checks" => "M12 2 3.5 5.5V12c0 5 5 8 8.5 10 3.5-2 8.5-5 8.5-10V5.5L12 2ZM8 12l3 3 5-6",
        "checks_parts" => "M12 3 2 8l10 5 10-5L12 3zM2 12l10 5 10-5M2 16l10 5 10-5",
        "eye" => "M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12zM9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0z",
        "eye_closed" => {
            "M3 3l18 18M10.6 5.1A10 10 0 0 1 12 5c6 0 10 7 10 7a17 17 0 0 1-3 3.6M6.6 6.6A17 17 0 0 0 2 12s4 7 10 7a9.6 9.6 0 0 0 4.4-1"
        }
        "outliner" => {
            "M5 3h6a1 1 0 0 1 1 1v2a1 1 0 0 1 -1 1h-6a1 1 0 0 1 -1 -1v-2a1 1 0 0 1 1 -1zM6 7v12h5M6 13h5M12 11h7a1 1 0 0 1 1 1v2a1 1 0 0 1 -1 1h-7a1 1 0 0 1 -1 -1v-2a1 1 0 0 1 1 -1zM12 17h7a1 1 0 0 1 1 1v2a1 1 0 0 1 -1 1h-7a1 1 0 0 1 -1 -1v-2a1 1 0 0 1 1 -1z"
        }
        "time_estimates_sanding" => "M3 12l10-5 8 4-10 5zM3 12v4l8 4v-4M11 20l10-5v-4",
        "time_estimates_finishing" | "settings/stock/finishes" => {
            "M10 3h4v7h-4zM6 10h12v11H6zM6 14h12M10 21v-3M14 21v-3"
        }
        "time_estimates_pre_stain" => {
            "M12 3s5 5.4 5 9a5 5 0 0 1-10 0c0-3.6 5-9 5-9zM10 12h4M6 21h12"
        }
        "time_estimates_stain" => {
            "M12 3s5 5.4 5 9a5 5 0 0 1-10 0c0-3.6 5-9 5-9zM11.4 12a0.6 0.6 0 1 0 1.2 0a0.6 0.6 0 1 0 -1.2 0zM6 21h12"
        }
        "time_estimates_varnish" => {
            "M12 3l7 2.5v6c0 4.5-3 7.5-7 9.5-4-2-7-5-7-9.5v-6zM8.5 12l2.5 2.5 4.5-5"
        }
        "time_cost_estimates" => "M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0zM12 7v5l3.5 2",
        "components" | "component" => "M12 3l8 4.5v9L12 21l-8-4.5v-9zM4 7.5l8 4.5 8-4.5M12 12v9",
        "geometry" => {
            "M11 6.2L5.4 16.8M13 6.2l5.6 10.6M6.3 18.5h11.4M10.2 4.5a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0 -3.6 0zM2.7 18.5a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0 -3.6 0zM17.7 18.5a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0 -3.6 0z"
        }
        "edge" => {
            "M3.2 19a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0 -3.6 0zM17.2 5a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0 -3.6 0zM6.3 17.7L17.7 6.3"
        }
        "face" => "M8 6h13l-5 12H3z",
        "text" => "M6 7V5h12v2M12 5v14M9.5 19h5",
        "units" => {
            "M4 8h16a1 1 0 0 1 1 1v6a1 1 0 0 1 -1 1h-16a1 1 0 0 1 -1 -1v-6a1 1 0 0 1 1 -1zM7 8v3M12 8v4M17 8v3"
        }
        "dimension" => "M4 5v14M20 5v14M4 12h16M7 9l-3 3 3 3M17 9l3 3-3 3",
        "tags" => {
            "M4 4h7.5l9.5 9.5-7.5 7.5L4 11.5zM7.2 8.3a1.1 1.1 0 1 0 2.2 0a1.1 1.1 0 1 0 -2.2 0z"
        }
        "display" => {
            "M4 4h16a1 1 0 0 1 1 1v10a1 1 0 0 1 -1 1h-16a1 1 0 0 1 -1 -1v-10a1 1 0 0 1 1 -1zM12 16v4M8 20h8"
        }
        "edge_style" => {
            "M3.4 5a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0 -3.2 0zM3.4 19a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0 -3.2 0zM17.4 5a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0 -3.2 0zM5 6.6v10.8M6.6 5h10.8M10 19l9-9"
        }
        "sections" => "M4 8l8-4 8 4-8 4zM4 8v8l8 4 8-4V8M1.5 14h3M7 14h3M14 14h3M19.5 14h3",
        "fog" => "M7 6h10M4 10h16M6 14h12M3 18h18",
        "display_environment" => {
            "M2.5 19l6-9 4 6 2.5-3.5 6.5 6.5zM14.5 6.5a2.5 2.5 0 1 0 5 0a2.5 2.5 0 1 0 -5 0z"
        }
        "history" => "M5.5 7.3A8 8 0 1 1 4 12M5 3.5v4h4M12 8v4l3 2",
        "apply" => "M5 12l5 5 9-10",
        "undo" => "M9 14L4 9l5-5M4 9h11a5 5 0 0 1 0 10h-3",
        "redo" => "M15 14l5-5-5-5M20 9H9a5 5 0 0 0 0 10h3",
        "origin" => "M12 13V4M12 13l-8 5M12 13l8 5",
        "fit" => {
            "M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M12 7.5l4 2.2v4.6l-4 2.2-4-2.2V9.7zM8 9.7l4 2.3 4-2.3M12 12v4.5"
        }
        "fit_selection" => "M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M9 8l7 4-3.2.9-1.5 3.1z",
        "sun" | "shadows" => {
            "M8 12a4 4 0 1 0 8 0a4 4 0 1 0 -8 0zM12 2v2M12 20v2M2 12h2M20 12h2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"
        }
        "moon" => "M20 14.5A8.5 8.5 0 1 1 9.5 4 7 7 0 0 0 20 14.5z",
        "home" => "M3.5 11L12 4l8.5 7M6 9.5V20h12V9.5",
        "reference_volume" => "M4 8l8-4 8 4-8 4zM4 8v8l8 4 8-4V8M12 12v1.5M12 15v1.5M12 18v1.5",
        _ => return None,
    })
}

/// Draw `path` inside `rect` in one color.
pub(crate) fn paint(p: &egui::Painter, rect: Rect, path: &str, color: Color32) {
    let scale = rect.width().min(rect.height()) / GRID;
    let stroke = Stroke::new(STROKE * scale, color);
    for (points, closed) in outlines(path) {
        let points: Vec<Pos2> = points
            .into_iter()
            .map(|point| rect.center() + (point - egui::Vec2::splat(GRID / 2.)).to_vec2() * scale)
            .collect();
        p.add(if closed {
            egui::Shape::closed_line(points, stroke)
        } else {
            egui::Shape::line(points, stroke)
        });
    }
}

/// Flatten an SVG path into polylines, and whether each one is closed.
fn outlines(path: &str) -> Vec<(Vec<Pos2>, bool)> {
    let path = BezPath::from_svg(path).expect("icon paths are constants checked by a test");
    let mut outlines: Vec<(Vec<Pos2>, bool)> = Vec::new();
    kurbo::flatten(path, 0.02, |element| match element {
        PathEl::MoveTo(point) => {
            outlines.push((vec![egui::pos2(point.x as f32, point.y as f32)], false));
        }
        PathEl::LineTo(point) => {
            if let Some((points, _)) = outlines.last_mut() {
                points.push(egui::pos2(point.x as f32, point.y as f32));
            }
        }
        PathEl::ClosePath => {
            if let Some((points, closed)) = outlines.last_mut() {
                // Arcs already end where they started.
                if points.len() > 2 && points[0].distance(points[points.len() - 1]) < 0.01 {
                    points.pop();
                }
                *closed = true;
            }
        }
        PathEl::QuadTo(..) | PathEl::CurveTo(..) => unreachable!("flattened to lines"),
    });
    outlines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_path_is_valid_and_stays_on_the_grid() {
        let tools = crate::icons::ALL_TOOLS.into_iter().filter_map(tool);
        let lines = crate::icons::LINE_ICONS.into_iter().filter_map(line);
        let bounds = Rect::from_min_size(Pos2::ZERO, egui::Vec2::splat(GRID)).shrink(0.5);
        let mut count = 0;
        for path in tools.chain(lines).chain([LAYERS, INTERACT]) {
            let outlines = outlines(path);
            assert!(!outlines.is_empty(), "{path}");
            for (points, _) in outlines {
                assert!(points.len() > 1, "{path}");
                assert!(points.iter().all(|point| bounds.contains(*point)), "{path}: {points:?}");
            }
            count += 1;
        }
        assert!(count > 100);
    }
}
