//! UI-only tests inspect shapes and interactions without uploading GPU textures.
use eframe::egui;

/// A minimal Parts entry, separate from any loose test geometry on the XY plane.
pub(crate) fn add_part(model: &mut benchup_core::Model) -> u64 {
    use glam::DVec3;
    let edge = model.add_edge(DVec3::Z, DVec3::Z + DVec3::X).unwrap();
    model.make_object(&[edge].into(), false, "Rail").unwrap()
}

pub(crate) trait ContextExt {
    fn run_test_ui(
        &self,
        input: egui::RawInput,
        ui: impl FnMut(&mut egui::Ui),
    ) -> egui::FullOutput;
}

impl ContextExt for egui::Context {
    fn run_test_ui(
        &self,
        input: egui::RawInput,
        ui: impl FnMut(&mut egui::Ui),
    ) -> egui::FullOutput {
        // Weighted text needs the bundled fonts, even without the full theme.
        let fonts = egui::Id::unique("test_fonts");
        if !self.data_mut(|data| std::mem::replace(data.get_temp_mut_or_default(fonts), true)) {
            crate::theme::install_fonts(self);
        }
        let mut output = self.run_ui(input, ui);
        // GPU integration tests use run_ui directly and apply their own deltas.
        output.textures_delta.clear();
        output
    }
}
