//! The lath's settings in the Selection section: size, held ends, and how fair it is.
use super::*;
use crate::inspector_table::{Column, InspectorTable};
use benchup_core::{ConstructionGuide, LathShape, tr};

/// What was worked out about the selected lath, until the model or the selection changes.
pub(super) struct LathCache {
    revision: u64,
    id: u64,
    moves: Vec<Option<f64>>,
}

impl BenchUpApp {
    /// How far the lath moves at the chosen pin when that is pulled out.
    pub(super) fn lath_pin_effect(&mut self) -> Option<f64> {
        let (id, pin) = self.selected_lath().zip(self.chosen_lath_pin())?;
        let revision = self.document_model.revision();
        if self.lath_cache.as_ref().is_none_or(|c| c.revision != revision || c.id != id) {
            self.lath_cache = Some(LathCache { revision, id, moves: self.doc.model.guides[&id].pin_moves() });
        }
        *self.lath_cache.as_ref()?.moves.get(pin)?
    }

    /// Give a bow another width, its middle staying in place, or another height on the same side.
    pub(super) fn resize_bow(&mut self, id: u64, width: f64, height: f64, ctx: &egui::Context) {
        let Some(guide) = self.doc.model.guides.get(&id) else { return };
        let (pins, Some(lath)) = (guide.lath_pins(), &guide.lath) else { return };
        let [start, top, end] = pins[..] else { return };
        let middle = (start + end) * 0.5;
        let half = (end - start).normalize_or_zero() * (width * 0.5);
        let up = (top - middle).normalize_or_zero();
        // Ends that do not move stay exactly where they are.
        let [a, b] = if (width - start.distance(end)).abs() < 1e-9 { [start, end] } else { [middle - half, middle + half] };
        let show_bend = lath.show_bend;
        match ConstructionGuide::bow_between(a, b, middle + up * height, lath.normal) {
            Ok(mut guide) => {
                guide.lath.as_mut().unwrap().show_bend = show_bend;
                self.change_lath(id, guide, tr!("lath.change"), ctx);
            }
            Err(message) => self.say(ctx, message),
        }
    }

    pub(super) fn lath_inspector(&mut self, ui: &mut egui::Ui) {
        let id = self.selected_lath();
        if id.is_none() && self.tool != Tool::Lath {
            return;
        }
        if self.tool != Tool::Lath {
            ui.text_strong(tr!("tools.lath"));
        }
        let guide = id.map(|id| self.lath_drag.as_ref().filter(|d| d.id == id)
            .map_or_else(|| self.doc.model.guides[&id].clone(), |d| d.guide.clone()));
        let editable = self.lath_drag.is_none()
            && id.is_none_or(|id| !self.doc.model.is_locked(id) && self.shared_edit_allowed(ui.ctx()));
        let units = self.doc.display.units;
        if let Some((id, guide)) = id.zip(guide.as_ref()) {
            let lath = guide.lath.as_ref().unwrap();
            ui.add_enabled_ui(editable, |ui| match &lath.shape {
                LathShape::Bow { end, top } => {
                    let old = [guide.origin.distance(*end), top.distance((guide.origin + *end) * 0.5)];
                    let mut lengths = old;
                    let mut problem = None;
                    let mut table = InspectorTable::new(ui.available_width(), [Column::flex(1.); 2]).centered();
                    for (i, (key, label)) in [("lath_width", tr!("lath.width")), ("lath_height", tr!("lath.height"))].into_iter().enumerate() {
                        let shown = units.format_length(old[i]);
                        let mut typed = None;
                        table.field(ui, key, label, |ui| {
                            // The id holds what is shown, so that undo ends a half-typed value.
                            let field = ui.make_persistent_id((key, id, &shown));
                            let mut response = None;
                            typed = selection_toolbar::dimension_field(ui, field, &shown, editable, |ui, edit| {
                                let r = ui.add(edit.desired_width(ui.available_width())).accessible_name(label);
                                response = Some(r.clone());
                                r
                            });
                            response.unwrap()
                        });
                        if let Some(text) = typed {
                            match precision::positive_length(&text, units.length) {
                                Ok(length) => lengths[i] = length,
                                Err(message) => problem = Some(message),
                            }
                        }
                    }
                    if let Some(message) = problem {
                        self.say(ui.ctx(), message);
                    } else if lengths != old {
                        self.resize_bow(id, lengths[0], lengths[1], ui.ctx());
                    }
                }
                LathShape::Pins { ends, .. } => {
                    // In a flat plane nothing is level or plumb in particular.
                    let level = lath.normal.cross(DVec3::Z).try_normalize();
                    let plumb = (lath.normal.z.abs() < 1e-6).then_some(DVec3::Z);
                    let mut table = InspectorTable::new(ui.available_width(), [Column::flex(1.); 2]).centered();
                    for (last, key, label) in [(false, "lath_start", tr!("lath.start_end")), (true, "lath_end", tr!("lath.last_end"))] {
                        let held = ends[usize::from(last)];
                        let is = |way: Option<DVec3>| held.zip(way).is_some_and(|(a, b)| a.cross(b).length() < 1e-6);
                        let now = match held {
                            None => tr!("lath.free"),
                            _ if is(level) => tr!("lath.level"),
                            _ if is(plumb) => tr!("lath.plumb"),
                            _ => tr!("lath.along_a_line"),
                        };
                        table.field(ui, key, label, |ui| {
                            crate::theme::select_box((key, id)).width(ui.available_width()).selected_text(now).show_ui(ui, |ui| {
                                for (text, way) in [(tr!("lath.free"), None), (tr!("lath.level"), level), (tr!("lath.plumb"), plumb)] {
                                    if (way.is_some() || text == tr!("lath.free")) && ui.selectable_label(now == text, text).clicked() && now != text {
                                        self.hold_lath_end(id, last, way, ui.ctx());
                                    }
                                }
                                if ui.selectable_label(now == tr!("lath.along_a_line"), tr!("lath.along_a_line")).clicked() {
                                    self.start_lath_end_pick(id, last);
                                }
                            }).response
                        });
                    }
                }
            });
            ui.text_label(match guide.tightest() {
                Some((radius, _)) => tr!("lath.tightest_radius", radius = units.format_length(radius)),
                None => tr!("lath.straight").to_owned(),
            });
            if matches!(lath.shape, LathShape::Pins { .. }) && self.tool == Tool::Lath && self.lath_drag.is_none() {
                if let Some(distance) = self.lath_pin_effect() {
                    ui.text_label(tr!("lath.without_this_pin", distance = units.format_length(distance)));
                } else if self.chosen_lath_pin().is_none() {
                    ui.text_weak(tr!("lath.choose_a_pin"));
                }
            }
        }
        let old = guide.as_ref().and_then(|g| g.lath.as_ref()).map_or(self.lath_settings.show_bend, |l| l.show_bend);
        let mut show_bend = old;
        ui.add_enabled(editable, egui::Checkbox::new(&mut show_bend, tr!("lath.show_bend")));
        if show_bend != old {
            self.lath_settings.show_bend = show_bend;
            if let Some((id, mut guide)) = id.zip(guide) {
                guide.lath.as_mut().unwrap().show_bend = show_bend;
                self.change_lath(id, guide, tr!("lath.change"), ui.ctx());
            }
        }
        ui.add_space(12.);
    }
}
