//! The radius of the selected circle or arc, and an arc's angle, in the Selection section.
use super::*;
use crate::inspector_table::{Column, InspectorTable};
use benchup_core::{ConstructionGuide, tr};

impl BenchUpApp {
    /// The one circle or arc in the selection.
    fn selected_circle(&self) -> Option<u64> {
        let mut circles = self.selected.iter().copied()
            .filter(|id| self.doc.model.guides.get(id).is_some_and(|g| g.circle.is_some()));
        let circle = circles.next()?;
        circles.next().is_none().then_some(circle)
    }

    pub(super) fn change_circle(&mut self, id: u64, guide: Result<ConstructionGuide, &'static str>, ctx: &egui::Context) {
        let before = self.doc.model.clone();
        if let Err(message) = guide.and_then(|guide| self.doc.model.set_circle(id, guide)) {
            return self.say(ctx, message);
        }
        // A typed value would go to the circle as it was struck.
        self.measurement = None;
        self.length_input.clear();
        self.finish_edit(tr!("compass.change"), before, ctx);
    }

    pub(super) fn compass_inspector(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.selected_circle() else { return };
        let guide = self.doc.model.guides[&id].clone();
        let (Some(radius), Some(circle)) = (guide.radius(), &guide.circle) else { return };
        let full = guide.is_full_circle();
        ui.text_strong(if full { tr!("tools.circle") } else { tr!("tools.arc") });
        let editable = !self.doc.model.is_locked(id) && self.shared_edit_allowed(ui.ctx());
        let units = self.doc.display.units;
        let mut changed = None;
        ui.add_enabled_ui(editable, |ui| {
            let mut table = InspectorTable::new(ui.available_width(), [Column::flex(1.); 2]).centered();
            let radius = ("compass_radius", tr!("app.radius"), units.format_length(radius));
            let angle = ("compass_angle", tr!("app.angle"), units.format_angle(circle.sweep.to_degrees()));
            for (i, (key, label, shown)) in [radius, angle].into_iter().take(if full { 1 } else { 2 }).enumerate() {
                table.field(ui, key, label, |ui| {
                    // The id holds what is shown, so that undo ends a half-typed value.
                    let field = ui.make_persistent_id((key, id, &shown));
                    let mut response = None;
                    let typed = selection_toolbar::dimension_field(ui, field, &shown, editable, |ui, edit| {
                        let r = ui.add(edit.desired_width(ui.available_width())).accessible_name(label);
                        response = Some(r.clone());
                        r
                    });
                    if let Some(text) = typed {
                        changed = Some(if i == 0 {
                            precision::positive_length(&text, units.length).and_then(|r| guide.with_radius(r))
                        } else {
                            precision::angle(&text, units.angle).and_then(|degrees| guide.with_sweep(degrees.to_radians()))
                        });
                    }
                    response.unwrap()
                });
            }
        });
        if let Some(guide) = changed { self.change_circle(id, guide, ui.ctx()); }
        ui.add_space(12.);
    }
}
