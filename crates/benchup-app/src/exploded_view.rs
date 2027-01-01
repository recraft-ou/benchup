//! Inspection uses the shop drawing's rigid part offsets on evaluated geometry.
//! Keep one immutable pose for the GPU scene, pointer queries and camera framing.
use super::*;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Pose {
    source: Option<u64>,
    layout: Option<Layout>,
}

/// A single evaluated assembly supports both Parts and Checks inspection.
pub(super) struct Layout {
    pub(super) model: Arc<Model>,
    pub(super) offsets: Arc<std::collections::BTreeMap<u64, DVec3>>,
    fallback_vertices: Vec<(u64, DVec3)>,
}

impl BenchUpApp {
    pub(super) fn exploded_model(&mut self) -> Option<Arc<Model>> {
        // Selection can enter a nested board's editing scope. Its assembly
        // geometry and the offsets of neighbouring boards must remain stable.
        let source = self.picking_revision();
        if self.exploded_pose.source != Some(source) {
            let stock = &self.doc.model;
            let model = if stock.connections.is_empty() && stock.routes.is_empty() {
                stock
            } else {
                self.joinery_geometry
                    .update_in_scope(stock, JoineryScope::Assembly);
                &self.joinery_geometry.result.as_ref()?.model
            };
            self.exploded_pose = Pose {
                source: Some(source),
                layout: Layout::new(model),
            };
        }
        self.exploded_pose
            .layout
            .as_ref()
            .map(|pose| pose.model.clone())
    }

    pub(super) fn inspection_render_model(&mut self) -> Option<Arc<Model>> {
        self.exploded_model()?;
        Some(self.exploded_pose.layout.as_mut()?.render(
            self.inspection_separation,
            &self.doc.display,
            &mut self.scene_cache,
        ))
    }
}

impl Layout {
    pub(super) fn new(source: &Model) -> Option<Self> {
        let (model, offsets) = source.exploded_layout()?;
        Some(Self {
            model: Arc::new(model),
            offsets: Arc::new(offsets),
            fallback_vertices: Vec::new(),
        })
    }

    pub(super) fn render(
        &mut self,
        amount: f64,
        display: &benchup_core::DisplaySettings,
        scene: &mut renderer::SceneCache,
    ) -> Arc<Model> {
        let model = &self.model;
        if amount >= 1. {
            return model.clone();
        }
        if !display.x_ray
            && !display.section_cuts
            && !display.section_planes
            && !display.back_edges
            && !display.fog
            && !display.hidden_geometry
            && !display.hidden_objects
            && !display.profiles
            && !display.depth_cue
            && !display.extensions
            && !display.endpoints
            && !display.shadows
            && matches!(
                display.face_style,
                benchup_core::FaceStyle::Materials | benchup_core::FaceStyle::Shaded
            )
        {
            scene.explosion = Some((self.offsets.clone(), (amount - 1.) as f32));
            return model.clone();
        }
        // The precision renderer sorts transparent faces, clips sections and
        // computes shadows from actual positions. Only update detached vertices
        // during the short transition, never recalculate joinery or the layout.
        if self.fallback_vertices.is_empty() {
            for (&owner, &delta) in self.offsets.iter() {
                let mut vertices = BTreeSet::new();
                for id in &model.objects[&owner].entities {
                    if let Some(edge) = model.edges.get(id) {
                        vertices.extend([edge.a, edge.b]);
                    }
                    if let Some(face) = model.faces.get(id) {
                        vertices.extend(
                            face.vertices
                                .iter()
                                .chain(face.holes.iter().flatten())
                                .copied(),
                        );
                    }
                }
                self.fallback_vertices
                    .extend(vertices.into_iter().map(|id| (id, delta)));
            }
        }
        let mut frame = (**model).clone();
        for &(id, delta) in &self.fallback_vertices {
            frame.vertices.get_mut(&id).unwrap().position += delta * (amount - 1.);
        }
        Arc::new(frame)
    }
}

impl BenchUpApp {
    pub(super) fn exploded_bounds(&mut self) -> Option<(DVec3, DVec3)> {
        let model = self.exploded_model()?;
        self.render_model.update_detail(&model);
        self.render_model.visible_bounds()
    }

    pub(super) fn prepare_exploded_picking(&mut self) -> Option<Arc<Model>> {
        let model = self.exploded_model()?;
        let revision = self.render_model.update_detail(&model);
        self.render_face_cache.update_for_revision(&model, revision);
        self.render_entity_cache
            .update_for_revision(&model, revision);
        self.render_picking_cache.set_display(&self.doc.display);
        self.render_picking_cache.update(&self.render_face_cache);
        Some(model)
    }

    pub(super) fn exploded_pick(&mut self, pos: Pos2) -> Option<u64> {
        let model = self.prepare_exploded_picking()?;
        let hit = self.render_picking_cache.pick_hit(
            &model,
            &self.render_face_cache,
            &self.render_entity_cache,
            &self.doc.camera,
            dv(self.viewport.size()),
            dv(pos - self.viewport.min),
            6.,
            true,
            false,
        )?;
        // The exploded drawing separates nested boards independently. Select
        // that board, never a generated machining face or the outer assembly.
        self.render_entity_cache
            .parent(hit.primitive)
            .filter(|id| self.doc.model.objects.contains_key(id))
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt as _;

    #[test]
    fn exploded_birdhouse_renders_and_picks_the_same_retained_parts() {
        let doc =
            crate::project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup"))
                .unwrap();
        let mut app = BenchUpApp::with_document(doc, None, true);
        let original = app.doc.model.clone();
        let rect = Rect::from_min_size(egui::pos2(75., 40.), egui::vec2(1040., 740.));
        app.viewport = rect;
        let bounds = app.exploded_bounds().unwrap();
        let (lo, hi) = original.bounds().unwrap();
        assert!((bounds.1 - bounds.0).length() > (hi - lo).length());
        app.doc.display.design_exploded = true;
        app.fit_viewport_bounds(Some(bounds));
        let model = app.exploded_model().unwrap();
        let ctx = egui::Context::default();
        let render = |app: &mut BenchUpApp| {
            let _ = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1200., 900.))),
                    ..Default::default()
                },
                |ui| app.paint_scene_with_background(ui, rect, true, false, None),
            );
        };
        render(&mut app);
        assert!(Arc::ptr_eq(&app.render_model.shared(), &model));
        let revision = app.render_face_cache.revision();
        let size = dv(rect.size());
        let mut hits = BTreeSet::new();
        for &id in model.objects.keys() {
            let Some((min, max)) = model.selection_bounds(&BTreeSet::from([id])) else {
                continue;
            };
            let pixel = app.doc.camera.project((min + max) / 2., size).unwrap();
            if app.exploded_pick(rect.min + pv(pixel)) == Some(id) {
                hits.insert(id);
            }
        }
        assert!(
            hits.len() >= 2,
            "expected separate board hits, got {hits:?}"
        );
        app.doc.camera.yaw += 0.1;
        app.selected = hits;
        render(&mut app);
        assert_eq!(revision, app.render_face_cache.revision());
        assert!(Arc::ptr_eq(&app.render_model.shared(), &model));
        app.doc.display.design_exploded = false;
        render(&mut app);
        assert!(!Arc::ptr_eq(&app.render_model.shared(), &model));
        assert_eq!(app.doc.model, original);
    }

    #[test]
    fn exploded_pick_targets_nested_board_and_respects_visibility_changes() {
        let mut app = BenchUpApp::with_document(Document::default(), None, true);
        app.viewport = Rect::from_min_size(Pos2::ZERO, egui::vec2(900., 600.));
        app.doc
            .camera
            .set_standard_view(benchup_core::StandardView::Top);
        let model = &mut app.doc.model;
        let mut parts = BTreeSet::new();
        for x in [0., 1.] {
            let start = DVec3::X * x;
            let edge = model.add_edge(start, start + DVec3::Y).unwrap();
            parts.insert(
                model
                    .make_object(&BTreeSet::from([edge]), false, "Rail")
                    .unwrap(),
            );
        }
        let group = model.make_object(&parts, false, "Frame").unwrap();
        let board = *model.objects[&group].entities.iter().next().unwrap();
        let bounds = app.exploded_bounds().unwrap();
        app.fit_viewport_bounds(Some(bounds));
        let pose = app.exploded_model().unwrap();
        let (min, max) = pose.selection_bounds(&BTreeSet::from([board])).unwrap();
        let pixel = app
            .doc
            .camera
            .project((min + max) / 2., dv(app.viewport.size()))
            .unwrap();
        assert_eq!(app.exploded_pick(app.viewport.min + pv(pixel)), Some(board));
        app.doc.model.edit_context = Some(group);
        assert!(Arc::ptr_eq(&app.exploded_model().unwrap(), &pose));
        app.doc.model.hidden.insert(board);
        assert!(app.exploded_bounds().is_none());
        assert!(app.exploded_pick(app.viewport.min + pv(pixel)).is_none());
    }
}
