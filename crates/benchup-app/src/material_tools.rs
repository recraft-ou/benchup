use super::*;
use benchup_core::FaceStyle;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum MaterialTool {
    #[default]
    Select,
    Orbit,
    Assign,
    Grain,
    Finish,
    Stock,
}

impl MaterialTool {
    fn tool(self) -> Tool {
        match self {
            Self::Select | Self::Finish | Self::Stock => Tool::Select,
            Self::Orbit => Tool::Orbit,
            Self::Assign => Tool::Paint,
            Self::Grain => Tool::GrainDirection,
        }
    }

    pub(super) fn from_tool(tool: Tool, paint_target: PaintTarget) -> Option<Self> {
        match tool {
            Tool::Select => Some(Self::Select),
            Tool::Orbit => Some(Self::Orbit),
            Tool::Paint if paint_target == PaintTarget::Material => Some(Self::Assign),
            Tool::GrainDirection => Some(Self::Grain),
            _ => None,
        }
    }

}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum GrainChoice {
    Length,
    Across,
    #[default]
    Custom,
}

impl BenchUpApp {
    pub(super) fn sync_material_tools(&mut self) {
        // Legacy material mode must never replace the Design toolbar or tool.
        self.tool_before_materials = None;
        self.material_tool = None;
    }

    pub(super) fn activate_material_tool(&mut self, choice: MaterialTool) {
        if choice == MaterialTool::Assign {
            self.paint_target = PaintTarget::Material;
        }
        self.set_tool(choice.tool());
        self.material_tool = Some(choice);
    }

    pub(super) fn active_material_tool(&self) -> Option<MaterialTool> {
        let choice = self.material_tool?;
        (self.doc.display.face_style == FaceStyle::Materials
            && self.tool == choice.tool()
            && (choice != MaterialTool::Assign || self.paint_target == PaintTarget::Material))
            .then_some(choice)
    }

    pub(super) fn material_grain_preset(&self) -> Option<usize> {
        if self.active_material_tool() != Some(MaterialTool::Grain) {
            return None;
        }
        match self.material_grain {
            GrainChoice::Length => Some(0),
            GrainChoice::Across => Some(1),
            GrainChoice::Custom => None,
        }
    }

    pub(super) fn material_tool_hint(&self) -> Option<std::borrow::Cow<'static, str>> {
        match self.active_material_tool()? {
            MaterialTool::Assign => Some(
                self.active_material_brush()
                    .and_then(|id| self.doc.model.stock_materials.get(&id))
                    .map_or_else(
                        || tr!("design.choose_brush").into(),
                        |material| {
                            tr!("design.assign_brush_hint", name = material.name.as_str()).into()
                        },
                    ),
            ),
            MaterialTool::Grain if self.material_grain_preset().is_some() => {
                Some(tr!("design.grain_brush_hint").into())
            }
            _ => None,
        }
    }

}
