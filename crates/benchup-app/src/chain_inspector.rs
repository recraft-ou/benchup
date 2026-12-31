//! The chain guide's settings in the Selection section: size, load, and how
//! much of it runs inside the timbers selected with it.
use super::*;
use crate::inspector_table::{Column, InspectorTable};
use benchup_core::{ChainFit, ChainSettings, tr};

/// The last measured fit, until the model or the selection changes.
pub(super) struct FitCache {
    revision: u64,
    selected: BTreeSet<u64>,
    fit: Option<ChainFit>,
}

impl BenchUpApp {
    /// The one chain in the selection; other selected things are what it is measured against.
    pub(super) fn selected_chain(&self) -> Option<u64> {
        let mut chains = self.selected.iter().copied()
            .filter(|id| self.doc.model.guides.get(id).is_some_and(|g| g.chain.is_some()));
        let chain = chains.next()?;
        chains.next().is_none().then_some(chain)
    }

    /// Change the selected chain as one undo step; its load is kept for the next chain.
    pub(super) fn change_chain(&mut self, id: u64, width: f64, height: f64, settings: ChainSettings, ctx: &egui::Context) {
        let Some((start, end)) = self.doc.model.guides.get(&id)
            .and_then(|g| Some((g.origin, g.chain.as_ref()?.end))) else { return };
        let old = start.distance(end);
        // Both feet move, so that the crown stays where it is.
        let half = if (width - old).abs() < 1e-9 { (end - start) * 0.5 } else { (end - start) * (0.5 * width / old) };
        let middle = (start + end) * 0.5;
        let before = self.doc.model.clone();
        match self.doc.model.set_chain(id, middle - half, middle + half, height, settings) {
            Ok(()) => {
                self.chain_settings = settings;
                // A typed value would go to the chain as it was drawn.
                self.measurement = None;
                self.finish_edit(tr!("chain.change"), before, ctx);
            }
            Err(message) => self.say(ctx, message),
        }
    }

    pub(super) fn chain_inspector(&mut self, ui: &mut egui::Ui) {
        let chain = self.selected_chain();
        if chain.is_none() && self.tool != Tool::Chain {
            return;
        }
        let guide = chain.map(|id| &self.doc.model.guides[&id]);
        let old = guide.and_then(|g| g.chain.as_ref()).map_or(self.chain_settings, |c| c.settings);
        let size = guide.and_then(|g| Some([g.chain_width()?, g.chain_height()?]));
        let editable = chain.is_none_or(|id| !self.doc.model.is_locked(id) && self.shared_edit_allowed(ui.ctx()));
        let units = self.doc.display.units;
        let mut settings = old;
        let mut lengths = size;
        let mut problem = None;
        // The active tool already shows its name above.
        if self.tool != Tool::Chain {
            ui.text_strong(tr!("tools.chain"));
        }
        ui.add_enabled_ui(editable, |ui| {
            let mut table = InspectorTable::new(ui.available_width(), [Column::flex(1.); 2]).centered();
            // The id holds what is shown, so that undo ends a half-typed value.
            let mut field = |ui: &mut egui::Ui, key: &str, label: &str, shown: String| {
                let mut typed = None;
                table.field(ui, key, label, |ui| {
                    let id = ui.make_persistent_id((key, chain, &shown));
                    let mut response = None;
                    typed = selection_toolbar::dimension_field(ui, id, &shown, editable, |ui, edit| {
                        let r = ui.add(edit.desired_width(ui.available_width())).accessible_name(label);
                        response = Some(r.clone());
                        r
                    });
                    response.unwrap()
                });
                typed
            };
            if let Some(lengths) = &mut lengths {
                for (i, (key, label)) in [("chain_width", tr!("chain.width")), ("chain_height", tr!("chain.height"))].into_iter().enumerate() {
                    if let Some(text) = field(ui, key, label, units.format_length(lengths[i])) {
                        match precision::positive_length(&text, units.length) {
                            Ok(length) => lengths[i] = length,
                            Err(message) => problem = Some(message),
                        }
                    }
                }
            }
            if let Some(text) = field(ui, "chain_ridge", tr!("chain.ridge_load"), format!("{} %", (old.ridge * 1000.).round() / 10.)) {
                match text.trim().trim_end_matches('%').trim().replace(',', ".").parse::<f64>() {
                    Ok(percent) if (0. ..=100.).contains(&percent) => settings.ridge = percent / 100.,
                    _ => problem = Some(tr!("chain.enter_0_to_100")),
                }
            }
            ui.text_weak(tr!("chain.other_load"));
            crate::theme::segment_group(ui, |ui| {
                let width = (ui.available_width() - ui.spacing().item_spacing.x).max(0.) * 0.5;
                for (own_weight, label) in [(false, tr!("chain.across_the_span")), (true, tr!("chain.own_weight"))] {
                    if ui.add_sized([width, ui.spacing().interact_size.y],
                        egui::Button::new(label).selected(old.own_weight == own_weight).wrap()).clicked() {
                        settings.own_weight = own_weight;
                    }
                }
            });
            ui.checkbox(&mut settings.one_side_lighter, tr!("chain.one_side_lighter"));
            ui.checkbox(&mut settings.marks, tr!("chain.marks"));
        });
        if let Some(message) = problem {
            self.say(ui.ctx(), message);
        } else if settings != old || lengths != size {
            match (chain, lengths) {
                (Some(id), Some([width, height])) => self.change_chain(id, width, height, settings, ui.ctx()),
                _ => self.chain_settings = settings,
            }
        }
        if let Some(fit) = chain.and_then(|id| self.chain_fit(id)) {
            ui.text_label(tr!("chain.inside_the_selected_parts", percent = format!("{:.0}", fit.inside * 100.)));
            if fit.furthest > 0. {
                ui.text_label(tr!("chain.furthest_out", distance = units.format_length(fit.furthest)));
            }
        }
        if let Some(push) = chain.and_then(|id| self.doc.model.guides.get(&id)).and_then(|g| g.chain_push()) {
            let [a, b] = push.angles.map(|a| format!("{a:.0}°"));
            ui.text_label(tr!("chain.outward_push", percent = format!("{:.0}", push.outward * 100.)));
            ui.text_label(tr!("chain.angle_at_the_feet", angle = if a == b { a } else { format!("{a} / {b}") }));
        }
        if let Some(id) = chain.filter(|_| editable) {
            self.chain_placing_inspector(ui, id);
        }
        ui.text_label(RichText::new(tr!("chain.not_a_strength_calculation")).small().color(Palette::for_ui(ui).muted));
        ui.add_space(12.);
    }

    pub(super) fn chain_fit(&mut self, id: u64) -> Option<ChainFit> {
        let revision = self.document_model.revision();
        if self.selected.len() < 2 {
            return None;
        }
        if self.chain_fit_cache.as_ref().is_none_or(|c| c.revision != revision || c.selected != self.selected) {
            let parts = self.selected.iter().copied().filter(|other| *other != id).collect();
            self.chain_fit_cache = Some(FitCache {
                revision,
                selected: self.selected.clone(),
                fit: self.doc.model.chain_fit(&self.doc.model.guides[&id], &parts),
            });
        }
        self.chain_fit_cache.as_ref()?.fit
    }
}
