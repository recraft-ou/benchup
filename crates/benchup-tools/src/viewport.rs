//! Names and descriptions for framing commands handled by the live app.

#[derive(Clone, Copy)]
pub enum ViewportAction {
    FitModel,
    FitSelection,
    CenterOnOrigin,
}

impl ViewportAction {
    pub const ALL: [Self; 3] = [Self::FitModel, Self::FitSelection, Self::CenterOnOrigin];

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::FitModel => "fit_view",
            Self::FitSelection => "fit_selection_view",
            Self::CenterOnOrigin => "center_view_on_origin",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::FitModel => "Fit the model to the current viewport in the open BenchUp app.",
            Self::FitSelection => {
                "Fit the designer's current selection to the viewport in the open BenchUp app. If the selection has no geometry to frame, returns framed: false without moving the camera."
            }
            Self::CenterOnOrigin => {
                "Center the viewport in the open BenchUp app on the axis origin (0, 0, 0), preserving its zoom and orientation."
            }
        }
    }
}
