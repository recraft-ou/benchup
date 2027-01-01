//! Explain why a completed cut list has no rows and offer the next model edit.
use super::*;
use crate::empty_state::{EmptyState, Illustration};
use crate::inspector_table::{Column, InspectorTable, inspector_field};
use benchup_core::MaterialId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Empty {
    New,
    Flat(u64),
    Material(u64),
    Selection,
    Hidden(u64),
    Failed,
}

#[derive(Default)]
pub(super) struct EmptyStateCache {
    // Geometry is inspected once per failed scope, never on every repaint.
    diagnosis: Option<(u64, BTreeSet<u64>, Empty)>,
    dialog: Option<Dialog>,
}

struct Dialog {
    reason: Empty,
    dimensions_mm: [f64; 3],
    material: Option<MaterialId>,
}

impl EmptyStateCache {
    pub(super) fn reason(
        &mut self,
        model: &Model,
        revision: u64,
        scope: &BTreeSet<u64>,
        message: &str,
    ) -> Empty {
        // The report API returns localized strings. Only its explicit no-parts
        // result is recoverable by editing the model. Surface other failures.
        if message != tr!("cutting_plan.no_visible_three_dimensional_parts_with_assigned_stock") {
            return Empty::Failed;
        }
        if let Some((rev, saved, reason)) = &self.diagnosis
            && *rev == revision
            && saved == scope
        {
            return *reason;
        }
        let reason = Empty::diagnose(model, scope);
        self.diagnosis = Some((revision, scope.clone(), reason));
        reason
    }
}

impl Empty {
    fn diagnose(model: &Model, scope: &BTreeSet<u64>) -> Self {
        // A selected rectangle may be the only part, or a filter may be
        // excluding usable stock. Offer Whole project only when it helps.
        if !scope.is_empty()
            && model
                .objects
                .values()
                .any(|object| model.object_stock_material(object).is_some())
            && !crate::cutting_plan::CuttingPlan::project_materials(model, Default::default())
                .0
                .groups
                .is_empty()
        {
            return Self::Selection;
        }
        let selected = model.expand_entities(scope);
        let mut hidden = None;
        let mut flat = None;
        let mut inspect = |ids: &BTreeSet<u64>| {
            if !scope.is_empty() && ids.is_disjoint(&selected) {
                return None;
            }
            let mut faces = ids
                .iter()
                .filter_map(|id| model.faces.get(id))
                .filter(|face| !model.reference_images.contains_key(&face.id));
            let face = faces.find(|face| {
                if model.is_hidden(face.id) {
                    hidden.get_or_insert(Self::Hidden(face.id));
                    false
                } else {
                    true
                }
            })?;
            // Measure along the face normal, including for a tilted sketch.
            let plane = benchup_core::faces::plane(model, &face.vertices)?;
            let has_depth = faces.any(|other| {
                other.vertices.iter().any(|v| {
                    (model.vertices[v].position - plane.origin)
                        .dot(plane.normal)
                        .abs()
                        >= 0.00005
                })
            });
            if has_depth {
                return Some(Self::Material(face.id));
            }
            flat.get_or_insert(Self::Flat(face.id));
            None
        };
        for object in model.objects.values() {
            if let Some(reason) = inspect(&object.entities) {
                return reason;
            }
        }
        // Loose faces have no stock owner. Group only the connected body
        // when the user confirms the edit, leaving other geometry untouched.
        let mut loose: BTreeSet<_> = model
            .root_entities()
            .into_iter()
            .filter(|id| model.faces.contains_key(id))
            .collect();
        if !loose.is_empty() {
            let mut root;
            let model = if model.edit_context.is_some() {
                root = model.clone();
                root.edit_context = None;
                &root
            } else {
                model
            };
            while let Some(face) = loose.pop_first() {
                if let Ok(ids) = model.solid_entities(face) {
                    for id in &ids {
                        loose.remove(id);
                    }
                    if let Some(reason) = inspect(&ids) {
                        return reason;
                    }
                }
            }
        }
        flat.or(hidden).unwrap_or(if scope.is_empty() {
            Self::New
        } else {
            Self::Selection
        })
    }

    fn label(self) -> &'static str {
        match self {
            Self::New => tr!("cutting_view.create_part"),
            Self::Flat(_) => tr!("cutting_view.set_thickness"),
            Self::Material(_) => tr!("cutting_view.choose_material"),
            Self::Selection => tr!("cutting_view.show_project"),
            Self::Hidden(_) => tr!("cutting_view.show_part"),
            Self::Failed => tr!("cutting_view.retry"),
        }
    }

    pub(super) fn show(self, ui: &mut egui::Ui, model: &Model) -> bool {
        let (illustration, title, description) = match self {
            Self::New => (
                Illustration::CutList,
                tr!("cutting_view.empty_title"),
                tr!("cutting_view.empty_hint"),
            ),
            Self::Flat(face) => (
                Illustration::Rectangle,
                if model.faces[&face].vertices.len() == 4 {
                    tr!("cutting_view.flat_title")
                } else {
                    tr!("cutting_view.set_thickness")
                },
                tr!("cutting_view.flat_hint"),
            ),
            Self::Material(_) => (
                Illustration::Material,
                tr!("cutting_view.material_title"),
                tr!("cutting_view.material_hint"),
            ),
            Self::Selection => (
                Illustration::Selection,
                tr!("cutting_view.selection_title"),
                tr!("cutting_view.selection_hint"),
            ),
            Self::Hidden(_) => (
                Illustration::Hidden,
                tr!("cutting_view.hidden_title"),
                tr!("cutting_view.hidden_hint"),
            ),
            Self::Failed => (
                Illustration::CutList,
                tr!("cutting_view.failed_title"),
                tr!("cutting_view.failed_hint"),
            ),
        };
        EmptyState::new(title, description)
            .illustrated(illustration)
            .show_action(ui, self.label())
    }

    pub(super) fn stock(self, ui: &mut egui::Ui) {
        let colors = Palette::for_ui(ui);
        ui.horizontal(|ui| {
            let (tile, _) = ui.allocate_exact_size(Vec2::splat(32.), Sense::hover());
            ui.painter().rect_filled(tile, 6, colors.canvas);
            icons::sized_line_icon(ui.painter(), tile.center(), "materials", colors.muted, 22.);
            ui.text_weak(if matches!(self, Self::Material(_)) {
                tr!("cutting_view.material_needed")
            } else {
                tr!("cutting_view.awaiting_plan")
            });
        });
    }

    pub(super) fn summary(self, ui: &mut egui::Ui, used_cost: bool) {
        let mut table =
            InspectorTable::new(ui.available_width(), [Column::flex(1.), Column::fixed(36.)]);
        let labels = [
            tr!("cutting_view.pieces"),
            tr!("cutting_view.net_area"),
            tr!("cutting_view.waste"),
            tr!("cutting_view.material_cost"),
            tr!("cutting_view.used_area_cost"),
        ];
        for (i, label) in labels
            .into_iter()
            .take(if used_cost { 5 } else { 4 })
            .enumerate()
        {
            table.row(ui, ("empty_cut_summary", i), |column, ui| {
                if column == 0 {
                    ui.text_label(label);
                } else {
                    ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                        if i == 0 && self != Self::Failed {
                            ui.text_label(RichText::new("0").semibold());
                        } else {
                            ui.text_weak("—");
                        }
                    });
                }
            });
        }
    }
}

impl BenchUpApp {
    pub(super) fn start_cut_action(
        &mut self,
        reason: Empty,
        selection: &mut bool,
        ctx: &egui::Context,
    ) {
        match reason {
            Empty::Selection => *selection = false,
            Empty::Failed => self.project.cut_view = Default::default(),
            Empty::Hidden(face) => {
                let before = self.doc.model.clone();
                let model = &mut self.doc.model;
                // A nested part can be hidden by a group, a tag, or both.
                for id in std::iter::successors(Some(face), |id| before.parent(*id)) {
                    model.hidden.remove(&id);
                    if let Some(tag) = model
                        .entity_tags
                        .get(&id)
                        .and_then(|tag| model.tags.get_mut(tag))
                    {
                        tag.visible = true;
                    }
                }
                self.finish_context_state_edit(tr!("context_menu.unhide"), before, ctx);
            }
            Empty::Flat(id) | Empty::Material(id) if self.doc.model.is_locked(id) => {
                self.say(
                    ctx,
                    tr!("core.edit_context.unlock_the_object_before_editing_it"),
                );
            }
            Empty::Material(_)
                if self.doc.model.stock_materials.is_empty()
                    && self.general_settings.stock.wood.is_empty() =>
            {
                self.open_material_settings(ctx);
            }
            _ => {
                self.project.cut_list.empty.dialog = Some(Dialog {
                    reason,
                    dimensions_mm: [900., 400., 18.],
                    material: None,
                });
            }
        }
        ctx.request_repaint();
    }

    pub(super) fn cut_action_dialog(&mut self, ctx: &egui::Context, revision: u64) {
        let state = &mut self.project.cut_list.empty;
        let Some(mut dialog) = state.dialog.take() else {
            return;
        };
        let reason = dialog.reason;
        if !state
            .diagnosis
            .as_ref()
            .is_some_and(|(rev, _, why)| *rev == revision && *why == reason)
        {
            return;
        }
        let units = self.doc.display.units;
        let mut cancel = false;
        let mut apply = false;
        let mut settings = false;
        let response = Modal::new("cut_list_part", 460.).show(ctx, |modal| {
            modal.header(|ui| {
                ui.text_heading(reason.label());
                if let Empty::Material(face) | Empty::Flat(face) = reason
                    && let Some(id) = self.doc.model.parent(face)
                    && let Some(size) = self.outliner_cache.part_size(&self.doc.model, revision, id)
                {
                    let name = &self.doc.model.objects[&id].name;
                    ui.text_weak(format!(
                        "{name} · {}",
                        sidebar::format_part_size(size.lengths(), units)
                    ));
                }
            });
            modal.body(|ui| {
                if matches!(reason, Empty::Material(_)) {
                    let mut choices: Vec<_> =
                        self.available_stock_materials().into_iter().collect();
                    choices.sort_by(|a, b| a.1.cmp(&b.1));
                    ui.vertical_centered_justified(|ui| {
                        for (id, material) in choices {
                            let color = self.general_settings.stock.wood_color(Some(id), &material);
                            let label = selection_toolbar::material_label(&material, units);
                            let button =
                                egui::Button::new((stock_settings::wood_swatch(color), label))
                                    .selected(dialog.material == Some(id))
                                    .wrap();
                            if ui.add(button).clicked() {
                                dialog.material = Some(id);
                            }
                        }
                        settings = ui.button(tr!("design.add_material")).clicked();
                    });
                } else {
                    let labels = [
                        tr!("app.length"),
                        tr!("app.width"),
                        tr!("stock_settings.thickness"),
                    ];
                    for (i, label) in labels.into_iter().enumerate() {
                        if reason != Empty::New && i < 2 {
                            continue;
                        }
                        inspector_field(ui, ("cut_list_dimension", i), label, |ui| {
                            ui.add_sized(
                                [ui.available_width(), ui.spacing().interact_size.y],
                                precision::mm_drag(&mut dialog.dimensions_mm[i], units)
                                    .range(0.1..=1_000_000.),
                            )
                        });
                    }
                }
            });
            modal.footer(|ui| {
                cancel = ui.button(tr!("common.cancel")).clicked();
                let (label, enabled) = match reason {
                    Empty::Material(_) => {
                        (tr!("app.assign_stock_material"), dialog.material.is_some())
                    }
                    Empty::Flat(_) => (tr!("tools.push_pull"), true),
                    _ => (tr!("common.create"), true),
                };
                apply = primary_button(ui, label, enabled).clicked();
            });
        });
        if settings {
            self.open_material_settings(ctx);
        } else if apply {
            self.apply_cut_dialog(ctx, dialog);
        } else if !cancel && !response.should_close() {
            self.project.cut_list.empty.dialog = Some(dialog);
        }
    }

    fn apply_cut_dialog(&mut self, ctx: &egui::Context, dialog: Dialog) {
        // Existing objects use the same assignment and undo path as Design.
        if let Empty::Material(face) = dialog.reason
            && let Some(owner) = self.doc.model.parent(face)
            && let Some(material) = dialog.material
        {
            self.assign_design_material(&[owner], Some(material), ctx);
            return;
        }
        let [length, width, thickness] = dialog.dimensions_mm.map(|v| v / 1000.);
        let mut model = self.doc.model.clone();
        let result = (|| {
            let name = tr!("tools.rectangle");
            let failed = tr!("sketch.create_failed");
            match dialog.reason {
                Empty::New => {
                    let x = DVec3::X * length;
                    let y = DVec3::Y * width;
                    let mut board = Model::solid_from_rectangle(
                        [DVec3::ZERO, x, x + y, y],
                        DVec3::Z * thickness,
                    )?;
                    board
                        .make_object(&board.root_entities(), false, name)
                        .ok_or(failed)?;
                    model.edit_context = None;
                    model
                        .paste_entities(&board, DVec3::ZERO)
                        .first()
                        .copied()
                        .ok_or(failed)
                }
                Empty::Flat(face) => {
                    model.edit_context = model.parent(face);
                    let cap = model.push_pull(face, thickness)?;
                    if let Some(owner) = model.edit_context {
                        Ok(owner)
                    } else {
                        let entities = model.solid_entities(cap)?;
                        model.make_object(&entities, false, name).ok_or(failed)
                    }
                }
                Empty::Material(face) => {
                    let material = dialog.material.ok_or(failed)?;
                    // For loose geometry, grouping and assignment are one undo step.
                    model.edit_context = None;
                    let entities = model.solid_entities(face)?;
                    let id = model
                        .make_object(&entities, false, tr!("assembly.part"))
                        .ok_or(failed)?;
                    let definition = self
                        .available_stock_materials()
                        .remove(&material)
                        .ok_or(failed)?;
                    model.stock_materials.insert(material, definition);
                    model.objects.get_mut(&id).unwrap().stock_material_id = Some(material);
                    Ok(id)
                }
                _ => unreachable!(),
            }
        })();
        let id = match result {
            Ok(id) => id,
            Err(message) => return self.say(ctx, message),
        };
        model.edit_context = model.parent(id);
        let before = std::mem::replace(&mut self.doc.model, model);
        let previous = std::mem::replace(&mut self.selected, BTreeSet::from([id]));
        if self.commit_changed_edit(dialog.reason.label(), before, ctx) {
            if dialog.material.is_some() && self.doc.project_id.is_none() {
                self.doc.project_id = Some(MaterialId::new_v4());
            }
            if self.cut_report_selection()
                && self
                    .cut_scope()
                    .iter()
                    .any(|id| !self.doc.model.contains_entity(id))
            {
                self.project.cut_scope = Some(self.selected.clone());
            }
            self.project.cut_list.reveal_part = Some(id);
        } else {
            self.selected = previous;
        }
    }
}
