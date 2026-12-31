//! Add knekts: the sizes for a row of struts between tie beams and rafters.
use super::*;
use crate::inspector_table::{Column, InspectorTable};
use benchup_core::{KnektSettings, tr};

/// Whether the selection can get knekts, until the model or the selection changes.
pub(super) struct KnektOffer {
    revision: u64,
    selected: BTreeSet<u64>,
    fits: bool,
}

impl BenchUpApp {
    pub(super) fn knekts_offered(&mut self, ctx: &egui::Context) -> bool {
        // A roof side has at least a rafter, a plate and a tie beam.
        if self.main_section != MainSection::Design || !(3..=300).contains(&self.selected.len()) {
            return false;
        }
        let revision = self.document_revision(ctx);
        if self.knekt_offer.as_ref().is_none_or(|o| o.revision != revision || o.selected != self.selected) {
            self.knekt_offer = Some(KnektOffer {
                revision,
                selected: self.selected.clone(),
                fits: self.doc.model.knekt_roles(&self.selected).is_ok(),
            });
        }
        self.knekt_offer.as_ref().is_some_and(|o| o.fits)
    }

    pub(super) fn knekt_window(&mut self, ctx: &egui::Context) {
        let Some(mut settings) = self.knekt_draft.take() else { return };
        let units = self.doc.display.units;
        let (mut create, mut cancel, mut problem) = (false, false, None);
        let response = Modal::new("add_knekts", 400.).show(ctx, |modal| {
            modal.header(|ui| {
                ui.text_heading(tr!("knekt.add_knekts"));
                ui.text_weak(tr!("knekt.a_strut_for_every_rafter"));
            });
            modal.body(|ui| {
                let mut table = InspectorTable::new(ui.available_width(), [Column::flex(1.6), Column::flex(1.)]).centered();
                let mut field = |ui: &mut egui::Ui, key: &str, label: &str, shown: String| {
                    let mut typed = None;
                    table.field(ui, key, label, |ui| {
                        let id = ui.make_persistent_id((key, &shown));
                        let mut response = None;
                        typed = selection_toolbar::dimension_field(ui, id, &shown, true, |ui, edit| {
                            let r = ui.add(edit.desired_width(ui.available_width())).accessible_name(label);
                            response = Some(r.clone());
                            r
                        });
                        response.unwrap()
                    });
                    typed
                };
                if let Some(text) = field(ui, "knekt_along", tr!("knekt.meets_the_rafter_at"), format!("{:.1} %", settings.along * 100.)) {
                    match text.trim().trim_end_matches('%').trim().replace(',', ".").parse::<f64>() {
                        Ok(percent) => settings.along = percent / 100.,
                        Err(_) => problem = Some(tr!("chain.enter_0_to_100")),
                    }
                }
                let KnektSettings { inside, knekt: [kw, kd], rail: [rw, rh], piece: [tw, th], .. } = &mut settings;
                for (key, label, length) in [
                    ("knekt_inside", tr!("knekt.rail_inside_the_wall_plate"), inside),
                    ("knekt_width", tr!("knekt.knekt_width"), kw), ("knekt_depth", tr!("knekt.knekt_depth"), kd),
                    ("knekt_tass_width", tr!("knekt.tass_width"), tw), ("knekt_tass_height", tr!("knekt.tass_height"), th),
                    ("knekt_rail_width", tr!("knekt.rail_width"), rw), ("knekt_rail_height", tr!("knekt.rail_height"), rh),
                ] {
                    if let Some(text) = field(ui, key, label, units.format_length(*length)) {
                        match precision::positive_length(&text, units.length) {
                            Ok(value) => *length = value,
                            Err(message) => problem = Some(message),
                        }
                    }
                }
                ui.add_space(8.);
                ui.text_weak(tr!("knekt.rafters_are_cut_off_on_the_tass"));
            });
            modal.footer(|ui| {
                cancel = ui.button(tr!("common.cancel")).clicked();
                create = primary_button(ui, tr!("knekt.add_knekts"), settings.valid()).clicked();
            });
        });
        if let Some(message) = problem {
            self.say(ctx, message);
        }
        if create {
            if !self.add_knekts(settings, ctx) {
                self.knekt_draft = Some(settings);
            }
        } else if !cancel && !response.should_close() {
            self.knekt_draft = Some(settings);
        }
    }

    pub(super) fn add_knekts(&mut self, settings: KnektSettings, ctx: &egui::Context) -> bool {
        let before = self.doc.model.clone();
        match self.doc.model.add_knekts(&self.selected, &settings) {
            Ok(row) => {
                self.knekt_settings = settings;
                self.selected = row.made().collect();
                self.finish_edit(tr!("knekt.add_knekts"), before, ctx);
                true
            }
            Err(message) => {
                self.say(ctx, message);
                false
            }
        }
    }
}
