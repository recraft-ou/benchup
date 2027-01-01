//! CNC layout in millimetres. Placements refer to body marks, never list offsets.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    pub width: f64,
    pub height: f64,
    pub thickness: f64,
    pub material: Option<String>,
    pub material_id: Option<crate::MaterialId>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub sheet: Option<usize>,
    pub x: f64,
    pub y: f64,
    /// Counterclockwise quarter turns viewed from face A.
    pub turns: u8,
    pub locked: bool,
    pub grain: bool,
}

impl Placement {
    pub fn size(self, size: glam::DVec2) -> glam::DVec2 {
        if self.turns % 2 == 0 {
            size
        } else {
            glam::DVec2::new(size.y, size.x)
        }
    }

    /// The local and sheet origins are both at the bottom left.
    pub fn project(self, size: glam::DVec2, p: glam::DVec2) -> glam::DVec2 {
        use glam::DVec2;
        DVec2::new(self.x, self.y)
            + match self.turns % 4 {
                0 => p,
                1 => DVec2::new(size.y - p.y, p.x),
                2 => size - p,
                _ => DVec2::new(p.y, size.x - p.x),
            }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plan {
    pub sheets: Vec<Sheet>,
    #[serde(deserialize_with = "crate::document::deserialize_map_or_empty_sequence")]
    pub placements: BTreeMap<String, Placement>,
    pub excluded: BTreeSet<String>,
    pub margin: f64,
    pub gap: f64,
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            sheets: vec![],
            placements: Default::default(),
            excluded: Default::default(),
            margin: 20.,
            gap: 16.,
        }
    }
}
