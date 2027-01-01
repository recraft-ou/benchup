#[macro_use]
pub mod i18n;
pub mod reference_images;
pub use reference_images::{ImageAsset, ImageFit, ImageSettings, ReferenceImage};

pub mod connections;
pub mod joinery;
pub mod router;
pub mod wood_glue;
mod cleanup;
mod weld;
pub mod annotations;
pub mod camera;
mod csg;
pub mod display;
pub mod design_checks;
pub mod document;
pub mod cnc_plan;
mod drawing_parts;
pub mod joint_drawing;
pub mod edit_context;
pub mod faces;
mod history;
mod import_geometry;
pub mod chain;
pub mod compass;
pub mod crossings;
pub mod lath;
pub mod square;
pub mod chain_timbers;
pub mod knekt;
pub mod guides;
pub mod inference;
pub mod measurements;
pub mod modeling;
pub mod objects;
pub mod parallel;
pub mod part_box;
pub mod part_contact;
pub mod part_groups;
pub mod wood_species;
mod reparent;
pub mod selection;
pub mod solids;
pub mod drill;
pub mod assembly;
pub mod drill_grid;
pub mod surface_treatment;
pub mod tags;
pub mod units;

pub use annotations::TextAnnotation;
pub use weld::Welded;
pub use chain::{Chain, ChainFit, ChainPush, ChainSettings};
pub use compass::CircleGuide;
pub use lath::{Lath, LathShape};
pub use chain_timbers::{BraceProposal, BraceSlope};
pub use knekt::{KnektRoles, KnektRow, KnektSettings};
pub use guides::ConstructionGuide;
pub use camera::{Camera, CameraView, Projection, Ray, StandardView};
pub use display::{DisplaySettings, FaceStyle};
pub use document::{DrawingMachining, DrawingSheet, DrawingSet, Document, DocumentCheckpoint, Edge, Face, History, Model, Vertex};
pub use edit_context::InstanceTransform;
pub use glam::{DVec2, DVec3};
pub use inference::{
    Axis, AxisGuide, Inference, MoveInference, Snap, infer, infer_move_with_snapping,
    infer_with_snapping,
};
pub use measurements::{Dimension, DimensionAnchor, angle_arc, angle_degrees};
pub use objects::{Object, ObjectKind, ReferenceFaces, StockMaterial};
pub use solids::SolidOperation;
pub use tags::Tag;
pub use units::{AngleUnit, AreaUnit, LengthFormat, LengthUnit, UnitPrecision, UnitSettings, VolumeUnit};

#[cfg(test)]
mod annotation_tests;
#[cfg(test)]
mod edit_context_tests;
#[cfg(test)]
mod measurement_tests;
#[cfg(test)]
mod modeling_tests;
#[cfg(test)]
mod move_inference_tests;
#[cfg(test)]
mod object_tests;
#[cfg(test)]
mod reference_inference_tests;
#[cfg(test)]
mod reparent_tests;
#[cfg(test)]
mod solid_tests;
#[cfg(test)]
mod surface_tests;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    #[default]
    Select,
    Line,
    Rectangle,
    Sketch,
    Image,
    Circle,
    Polygon,
    Freehand,
    Arc,
    PushPull,
    Flip,
    OuterShell,
    Union,
    Intersect,
    Trim,
    Split,
    #[serde(alias = "follow_me")]
    Scale,
    Offset,
    Move,
    Rotate,
    Paint,
    TapeMeasure,
    Protractor,
    Dimensions,
    Text,
    Erase,
    Orbit,
    GrainDirection,
    Walk,
    WoodGlue,
    Router,
    Clean,
    Chain,
    Lath,
    Square,
    Compass,
}

impl Tool {
    pub const SOLID: [Self; 6] = [
        Self::Flip,
        Self::OuterShell,
        Self::Union,
        Self::Intersect,
        Self::Trim,
        Self::Split,
    ];
    pub fn is_solid(self) -> bool {
        Self::SOLID.contains(&self)
    }

    pub const MEASURING: [Self; 8] = [
        Self::Dimensions,
        Self::TapeMeasure,
        Self::Protractor,
        Self::Square,
        Self::Compass,
        Self::Chain,
        Self::Lath,
        Self::Text,
    ];
    pub fn is_measuring(self) -> bool {
        Self::MEASURING.contains(&self)
    }
    // Menu placement is separate from interaction: Image uses rectangle
    // inference, while appearing with Text and the measurement tools.
    pub const MEASUREMENT_MENU: [Self; 8] = [
        Self::Dimensions,
        Self::Protractor,
        Self::Square,
        Self::Compass,
        Self::Chain,
        Self::Lath,
        Self::Text,
        Self::Image,
    ];
    /// Tools offered by the Sketch flyout.
    pub const DRAWING: [Self; 7] = [
        Self::Line,
        Self::Rectangle,
        Self::Circle,
        Self::Polygon,
        Self::Arc,
        Self::Freehand,
        Self::Sketch,
    ];
    pub const DRAWING_GROUPS: [&'static [Self]; 2] = {
        let (shapes, stock) = Self::DRAWING.split_at(Self::DRAWING.len() - 1);
        [shapes, stock]
    };
    pub fn is_rectangle(self) -> bool {
        matches!(self, Self::Rectangle | Self::Image | Self::Sketch)
    }
    pub fn is_drawing(self) -> bool {
        self == Self::Image || Self::DRAWING.contains(&self)
    }
    pub const ADVANCED: [Self; 2] = [Self::Scale, Self::Offset];
    pub const ADVANCED_GROUPS: [&'static [Self]; 3] =
        [&Self::ADVANCED, &Self::MEASUREMENT_MENU, &Self::SOLID];

    pub fn is_advanced(self) -> bool {
        Self::ADVANCED_GROUPS.iter().any(|group| group.contains(&self))
    }
    pub const ALL: [Self; 36] = [
        Self::Select,
        Self::Line,
        Self::Rectangle,
        Self::Circle,
        Self::Polygon,
        Self::Freehand,
        Self::Arc,
        Self::PushPull,
        Self::Flip,
        Self::OuterShell,
        Self::Union,
        Self::Intersect,
        Self::Trim,
        Self::Split,
        Self::Scale,
        Self::Offset,
        Self::Move,
        Self::Rotate,
        Self::Paint,
        Self::TapeMeasure,
        Self::Protractor,
        Self::Square,
        Self::Compass,
        Self::Chain,
        Self::Lath,
        Self::Text,
        Self::Image,
        Self::Dimensions,
        Self::Erase,
        Self::Orbit,
        Self::GrainDirection,
        Self::Walk,
        Self::WoodGlue,
        Self::Router,
        Self::Sketch,
        Self::Clean,
    ];
    pub const RAIL: [Self; 8] = [
        Self::Select,
        Self::Line,
        Self::Orbit,
        Self::PushPull,
        Self::Move,
        Self::Rotate,
        Self::TapeMeasure,
        Self::Scale,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Select => tr!("tools.select"),
            Self::Line => tr!("tools.line"),
            Self::Rectangle => tr!("tools.rectangle"),
            Self::Sketch => tr!("stock_settings.stock"),
            Self::Image => tr!("image_tools.image"),
            Self::Circle => tr!("tools.circle"),
            Self::Polygon => tr!("tools.polygon"),
            Self::Freehand => tr!("tools.freehand"),
            Self::Arc => tr!("tools.arc"),
            Self::PushPull => tr!("tools.push_pull"),
            Self::Flip => tr!("tools.flip"),
            Self::OuterShell => tr!("tools.combine"),
            Self::Union => tr!("tools.union"),
            Self::Intersect => tr!("tools.intersect"),
            Self::Trim => tr!("tools.trim"),
            Self::Split => tr!("tools.split"),
            Self::Scale => tr!("tools.scale"),
            Self::Offset => tr!("tools.offset"),
            Self::Move => tr!("tools.move"),
            Self::Rotate => tr!("tools.rotate"),
            Self::Paint => tr!("tools.paint"),
            Self::TapeMeasure => tr!("tools.tape_measure"),
            Self::Protractor => tr!("tools.protractor"),
            Self::Chain => tr!("tools.chain"),
            Self::Lath => tr!("tools.lath"),
            Self::Square => tr!("tools.square"),
            Self::Compass => tr!("tools.compass"),
            Self::Dimensions => tr!("tools.dimensions"),
            Self::Text => tr!("tools.text"),
            Self::Erase => tr!("tools.erase"),
            Self::Orbit => tr!("tools.orbit"),
            Self::GrainDirection => tr!("tools.grain_direction"),
            Self::Walk => "Walk",
            Self::WoodGlue => tr!("wood_glue.tool"),
            Self::Router => tr!("router.router"),
            Self::Clean => tr!("shaping.clean"),
        }
    }
    pub fn shortcut(self) -> &'static str {
        match self {
            Self::Select => "Space",
            Self::Line => "L",
            Self::Rectangle => "R",
            Self::Sketch => "",
            Self::Image => "J",
            Self::Circle => "C",
            Self::Polygon => "G",
            Self::Freehand => "D",
            Self::PushPull => "P",
            Self::Flip
            | Self::OuterShell
            | Self::Union
            | Self::Intersect
            | Self::Trim
            | Self::Split => "",
            Self::Scale => "S",
            Self::Offset => "F",
            Self::Move => "M",
            Self::Rotate => "Q",
            Self::Paint => "B",
            Self::TapeMeasure => "T",
            Self::Protractor => "A",
            Self::Dimensions => "I",
            Self::Arc | Self::Text | Self::GrainDirection | Self::Walk | Self::WoodGlue | Self::Router | Self::Clean | Self::Chain | Self::Lath | Self::Square | Self::Compass => "",
            Self::Erase => "E",
            Self::Orbit => "O",
        }
    }
    pub fn instructions(self) -> &'static str {
        match self {
            Self::Select => tr!("tools.click_an_edge_or_face_drag_to_box"),
            Self::Line => {
                tr!("tools.click_to_start_a_line_arrow_keys_lock")
            }
            Self::Rectangle => tr!("tools.click_two_opposite_corners_arrow_keys_lock_the"),
            Self::Sketch => tr!("sketch.instructions"),
            Self::Image => tr!("tools.image_instructions"),
            Self::Circle => {
                tr!("tools.click_the_center_then_a_point_on_the")
            }
            Self::Polygon => tr!("tools.click_the_center_then_a_vertex_arrow_keys"),
            Self::Freehand => {
                tr!("tools.drag_to_draw_release_to_finish_arrow_keys")
            }
            Self::Arc => tr!("tools.arc_instructions"),
            Self::Erase => tr!("tools.click_or_drag_across_edges_or_faces_to"),
            Self::Flip => {
                tr!("tools.select_geometry_choose_a_red_green_or_blue")
            }
            Self::OuterShell => tr!("tools.click_two_closed_solids_to_combine_their_outer"),
            Self::Union => tr!("tools.click_two_closed_solids_to_combine_their_volumes"),
            Self::Intersect => tr!("tools.click_groups_components_or_faces_to_keep_their"),
            Self::Trim => tr!("tools.click_the_cutter_first_then_the_solid_to"),
            Self::Split => {
                tr!("tools.click_two_closed_solids_to_keep_the_overlap")
            }
            Self::PushPull => {
                tr!("tools.click_a_face_move_along_its_normal_arrow")
            }
            Self::Scale => {
                tr!("tools.select_geometry_click_a_reference_point_move_or")
            }
            Self::Offset => {
                tr!("tools.click_a_face_near_its_boundary_move_inward")
            }
            Self::Move => {
                tr!("tools.select_geometry_click_a_base_point_and_destination")
            }
            Self::Rotate => {
                tr!("tools.select_geometry_click_a_pivot_reference_point_then")
            }
            Self::Paint => {
                tr!("tools.choose_a_color_and_face_or_group_in")
            }
            Self::TapeMeasure => tr!("tools.click_a_reference_edge_or_point_ctrl_command"),
            Self::Protractor => {
                tr!("tools.click_a_center_a_baseline_then_an_angle")
            }
            Self::Chain => tr!("tools.click_two_feet_then_the_crown"),
            Self::Lath => tr!("tools.lath_instructions"),
            Self::Square => tr!("tools.square_instructions"),
            Self::Compass => tr!("tools.compass_instructions"),
            Self::Dimensions => {
                tr!("tools.click_two_endpoints_then_click_to_place_the")
            }
            Self::Text => tr!("tools.click_an_object_then_click_to_place_its"),
            Self::Orbit => tr!("tools.drag_to_orbit_hold_shift_to_pan_scroll"),
            Self::GrainDirection => tr!("tools.place_the_grain_anchor"),
            Self::WoodGlue => tr!("wood_glue.instructions"),
            Self::Router => tr!("router.click_edges"),
            Self::Clean => tr!("shaping.clean_instructions"),
            Self::Walk => tr!("walk.walk_through_the_model_click_a_floor_face_to_place_yourself_at_eye_level"),
        }
    }
}

/// Stable identity shared by catalog entries and document material assignments.
pub type MaterialId = uuid::Uuid;

pub use document::SharedProject;

pub use history::{HistoryAuthor, HistoryAction};

#[cfg(test)]
mod face_center_tests;

#[cfg(test)]
mod visible_snap_tests;
mod relations;
pub use relations::{RelationKind, EdgeRelation};
mod parametric;
pub use parametric::Constraint;
