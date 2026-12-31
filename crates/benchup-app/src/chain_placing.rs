//! Placing timbers on a chain guide while the Chain tool is active: straight
//! braces between two timbers, and curved timbers along the chain.
use super::*;
use crate::inspector_table::{Column, InspectorTable};
use benchup_core::{BraceProposal, BraceSlope, tr};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ChainTimber {
    Brace,
    Curved,
}

/// Sizes and choices kept for the next timber. Lengths are metres.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct ChainTimberSettings {
    /// Width through the frame, and depth.
    pub(super) brace: [f64; 2],
    pub(super) timber: [f64; 2],
    pub(super) mirror: bool,
    /// The slope last chosen with Tab; without one the closest fitting is offered.
    pub(super) slope: Option<String>,
}

impl Default for ChainTimberSettings {
    fn default() -> Self {
        Self { brace: [0.1, 0.15], timber: [0.15, 0.2], mirror: true, slope: None }
    }
}

impl ChainTimberSettings {
    pub(super) fn checked(mut self) -> Self {
        let defaults = Self::default();
        for (size, default) in [(&mut self.brace, defaults.brace), (&mut self.timber, defaults.timber)] {
            if !size.iter().all(|s| (0.001..=10.).contains(s)) {
                *size = default;
            }
        }
        self
    }
}

pub(super) struct ChainPlacing {
    pub(super) guide: u64,
    pub(super) what: ChainTimber,
    /// The first end of a curved timber.
    pub(super) start: Option<DVec3>,
    pub(super) at: Option<DVec3>,
    pub(super) braces: Vec<BraceProposal>,
    /// What a click makes, seen from the side.
    pub(super) outlines: Vec<Vec<DVec3>>,
    pub(super) problem: Option<&'static str>,
}

pub(super) fn slope_key(slope: BraceSlope) -> &'static str {
    slope.name().unwrap_or("best")
}

impl BenchUpApp {
    pub(super) fn start_chain_placing(&mut self, guide: u64, what: ChainTimber) {
        // Switching tools clears the selection's measurement, never the chain.
        self.set_tool(Tool::Chain);
        self.chain_placing = Some(ChainPlacing {
            guide, what, start: None, at: None, braces: vec![], outlines: vec![], problem: None,
        });
        self.snap = None;
    }

    /// The timbers selected with the chain; without any the app looks at all of them.
    fn chain_placing_parts(&self, guide: u64) -> Option<BTreeSet<u64>> {
        let parts: BTreeSet<u64> = self.selected.iter().copied()
            .filter(|id| *id != guide && self.doc.model.objects.contains_key(id)).collect();
        (!parts.is_empty()).then_some(parts)
    }

    pub(super) fn update_chain_placing(&mut self, pos: Pos2) {
        self.snap = None;
        let Some(placing) = &self.chain_placing else { return };
        let Some(guide) = self.doc.model.guides.get(&placing.guide) else {
            self.chain_placing = None;
            return;
        };
        let at = guide.chain_at(&self.doc.camera, dv(self.viewport.size()), dv(pos - self.viewport.min), 40., |_| true)
            .map(|(p, _)| p);
        self.chain_placing.as_mut().unwrap().at = at;
        self.refresh_chain_placing(false);
    }

    /// Work out what a click makes. `changed` when sizes or timbers may have changed.
    pub(super) fn refresh_chain_placing(&mut self, changed: bool) {
        let Some(mut placing) = self.chain_placing.take() else { return };
        placing.outlines.clear();
        placing.problem = None;
        let settings = &self.chain_timbers;
        if let Some(at) = placing.at {
            match placing.what {
                ChainTimber::Brace => {
                    // One search serves the whole stretch between two timbers.
                    let same = !changed && placing.braces.first().is_some_and(|b| {
                        let along = b.free[1] - b.free[0];
                        (0. ..=along.length_squared()).contains(&(at - b.free[0]).dot(along))
                    });
                    if !same {
                        let parts = self.chain_placing_parts(placing.guide);
                        match self.doc.model.chain_braces(placing.guide, at, parts.as_ref(), settings.brace[1]) {
                            Ok(braces) => placing.braces = braces,
                            Err(message) => {
                                placing.braces.clear();
                                placing.problem = Some(message);
                            }
                        }
                    }
                    placing.outlines.extend(self.chosen_brace(&placing).map(|b| b.outline.clone()));
                }
                ChainTimber::Curved => if let Some(start) = placing.start {
                    match self.doc.model.chain_timber_outlines(placing.guide, start, at, settings.timber[1], settings.mirror) {
                        Ok(outlines) => placing.outlines = outlines,
                        Err(message) => placing.problem = Some(message),
                    }
                },
            }
        } else {
            placing.braces.clear();
        }
        self.chain_placing = Some(placing);
    }

    pub(super) fn chosen_brace<'a>(&self, placing: &'a ChainPlacing) -> Option<&'a BraceProposal> {
        let wanted = self.chain_timbers.slope.as_deref();
        placing.braces.iter().find(|b| Some(slope_key(b.slope)) == wanted).or(placing.braces.first())
    }

    /// Tab: the next slope that fits here. True when the key was used.
    pub(super) fn next_brace_slope(&mut self) -> bool {
        let Some(placing) = self.chain_placing.as_ref().filter(|p| p.what == ChainTimber::Brace) else { return false };
        if let Some(chosen) = self.chosen_brace(placing) {
            let i = placing.braces.iter().position(|b| b == chosen).unwrap();
            self.chain_timbers.slope = Some(slope_key(placing.braces[(i + 1) % placing.braces.len()].slope).into());
            self.refresh_chain_placing(false);
        }
        true
    }

    pub(super) fn chain_placing_click(&mut self, pos: Pos2, ctx: &egui::Context) {
        self.update_chain_placing(pos);
        let Some(placing) = &self.chain_placing else { return };
        if let Some(message) = placing.problem {
            self.say(ctx, message);
            return;
        }
        let Some(at) = placing.at else {
            self.say(ctx, tr!("chain.point_at_the_chain"));
            return;
        };
        let (guide, settings) = (placing.guide, self.chain_timbers.clone());
        let before = self.doc.model.clone();
        let result = match (placing.what, placing.start) {
            (ChainTimber::Brace, _) => {
                let Some(brace) = self.chosen_brace(placing).cloned() else { return };
                let parts = self.chain_placing_parts(guide);
                let [width, depth] = settings.brace;
                self.doc.model.add_chain_brace(guide, &brace, parts.as_ref(), width, depth, settings.mirror)
            }
            (ChainTimber::Curved, None) => {
                self.chain_placing.as_mut().unwrap().start = Some(at);
                return;
            }
            (ChainTimber::Curved, Some(start)) => {
                let [width, depth] = settings.timber;
                self.doc.model.add_chain_timber(guide, start, at, depth, width, settings.mirror)
            }
        };
        match result {
            Ok(_) => {
                let label = placing_label(self.chain_placing.as_ref().unwrap().what);
                self.finish_edit(label, before, ctx);
                if let Some(placing) = &mut self.chain_placing {
                    placing.start = None;
                }
                self.refresh_chain_placing(true);
            }
            Err(message) => self.say(ctx, message),
        }
    }

    /// Esc: first the started timber, then back to drawing chains.
    pub(super) fn cancel_chain_placing(&mut self) -> bool {
        let Some(placing) = &mut self.chain_placing else { return false };
        if placing.start.take().is_some() {
            self.refresh_chain_placing(false);
        } else {
            self.chain_placing = None;
        }
        true
    }

    pub(super) fn chain_placing_status(&self) -> Option<&'static str> {
        let placing = self.chain_placing.as_ref()?;
        Some(placing.problem.unwrap_or(match (placing.what, placing.start) {
            (ChainTimber::Brace, _) => tr!("chain.click_where_the_chain_runs_free"),
            (ChainTimber::Curved, None) => tr!("chain.click_the_first_end"),
            (ChainTimber::Curved, Some(_)) => tr!("chain.click_the_other_end"),
        }))
    }

    /// The slope, its angle, and how far the brace lies from the chain.
    pub(super) fn brace_label(&self) -> Option<String> {
        let brace = self.chosen_brace(self.chain_placing.as_ref()?)?;
        Some(tr!("chain.brace_label",
            slope = brace.slope.name().unwrap_or(tr!("chain.best_fit")),
            angle = format!("{:.1}°", brace.degrees),
            distance = self.doc.display.units.format_length(brace.off)))
    }

    pub(super) fn paint_chain_placing(&self, p: &egui::Painter, rect: Rect, color: Color32) {
        let Some(placing) = &self.chain_placing else { return };
        let (camera, size) = (&self.doc.camera, dv(rect.size()));
        let on_screen = |point: DVec3| Some(rect.min + pv(camera.project(point, size)?));
        for ring in &placing.outlines {
            let points: Vec<Pos2> = ring.iter().filter_map(|q| on_screen(*q)).collect();
            if points.len() == ring.len() {
                p.add(egui::Shape::closed_line(points, Stroke::new(2., color)));
            }
        }
        if let Some(at) = placing.at.and_then(on_screen) {
            p.circle_filled(at, 4., color);
        }
        if let Some(at) = placing.start.and_then(on_screen) {
            p.circle_stroke(at, 5., Stroke::new(2., color));
        }
        if let Some(label) = self.brace_label()
            && let Some(at) = placing.at.and_then(on_screen)
        {
            let galley = p.layout_no_wrap(label, egui::FontId::proportional(text_size::BODY), color);
            let corner = at + egui::vec2(14., -14. - galley.size().y);
            let palette = Palette::for_painter(p);
            p.rect_filled(Rect::from_min_size(corner, galley.size()).expand(4.), 4., palette.paper);
            p.galley(corner, galley, color);
        }
    }

    pub(super) fn chain_placing_inspector(&mut self, ui: &mut egui::Ui, guide: u64) {
        let active = self.chain_placing.as_ref().map(|p| p.what);
        let mut wanted = None;
        crate::theme::segment_group(ui, |ui| {
            let width = (ui.available_width() - ui.spacing().item_spacing.x).max(0.) * 0.5;
            for (what, label) in [(ChainTimber::Brace, tr!("chain.place_braces")), (ChainTimber::Curved, tr!("chain.curved_timber"))] {
                if ui.add_sized([width, ui.spacing().interact_size.y],
                    egui::Button::new(label).selected(active == Some(what)).wrap()).clicked() {
                    wanted = Some(what);
                }
            }
        });
        if let Some(what) = wanted {
            if active == Some(what) { self.chain_placing = None } else { self.start_chain_placing(guide, what) }
            return;
        }
        let Some(what) = active else { return };
        let units = self.doc.display.units;
        let old = self.chain_timbers.clone();
        let mut settings = old.clone();
        let mut problem = None;
        let size = match what {
            ChainTimber::Brace => &mut settings.brace,
            ChainTimber::Curved => &mut settings.timber,
        };
        let mut table = InspectorTable::new(ui.available_width(), [Column::flex(1.); 2]).centered();
        for (i, (key, label)) in [("chain_timber_width", tr!("chain.timber_width")), ("chain_timber_depth", tr!("chain.timber_depth"))].into_iter().enumerate() {
            let shown = units.format_length(size[i]);
            table.field(ui, key, label, |ui| {
                let id = ui.make_persistent_id((key, what as u8, &shown));
                let mut response = None;
                let typed = selection_toolbar::dimension_field(ui, id, &shown, true, |ui, edit| {
                    let r = ui.add(edit.desired_width(ui.available_width())).accessible_name(label);
                    response = Some(r.clone());
                    r
                });
                if let Some(text) = typed {
                    match precision::positive_length(&text, units.length) {
                        Ok(length) if (0.001..=10.).contains(&length) => size[i] = length,
                        Ok(_) => problem = Some(tr!("core.chain.choose_a_size_that_fits")),
                        Err(message) => problem = Some(message),
                    }
                }
                response.unwrap()
            });
        }
        ui.checkbox(&mut settings.mirror, tr!("chain.also_on_the_other_side"));
        if let Some(message) = problem {
            self.say(ui.ctx(), message);
        } else if settings != old {
            self.chain_timbers = settings;
            self.refresh_chain_placing(true);
        }
    }
}

fn placing_label(what: ChainTimber) -> &'static str {
    match what {
        ChainTimber::Brace => tr!("chain.add_brace"),
        ChainTimber::Curved => tr!("chain.add_curved_timber"),
    }
}
