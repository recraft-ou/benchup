//! Editing one joint can invalidate every subsequent cut on the same boards.
//! Keep one exact evaluation in flight and sample the latest draft when it finishes.
use super::*;
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub(super) struct Pending {
    source: Model,
    draft: Model,
    id: u64,
    matching: Vec<Peer>,
    affected: BTreeSet<u64>,
    receiver: Receiver<Option<Output>>,
}

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Prepared {
    pub defects: Vec<benchup_core::joinery::JointDefect>,
    pub crop: Option<Model>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Output {
    model: Model,
    errors: Vec<(u64, String)>,
    prepared: Option<Prepared>,
}

pub(super) fn replace_joint(
    model: &mut Model,
    id: u64,
    connection: Connection,
    matching: &[Peer],
    affected: &mut BTreeSet<u64>,
) {
    let swapped = model.connections[&id].members != connection.members;
    for peer in matching {
        if let Peer::Edit(other) = *peer {
            let c = model.connections.get_mut(&other).unwrap();
            if swapped {
                c.members.swap(0, 1);
            }
            c.operation = connection.operation.clone();
            affected.insert(other);
        }
    }
    model.connections.insert(id, connection);
}

fn evaluate(draft: &Model, id: u64, crop: bool) -> Output {
    let result = benchup_core::joinery::EvaluationCache::default().evaluate(draft);
    let joint = &draft.connections[&id];
    let members = joint.members;
    let prepared = if let ConnectionOperation::Joinery(settings) = &joint.operation
        && !result.errors.iter().any(|(failed, _)| *failed == id)
        && let Ok(options) = draft.prepare_joinery(members)
    {
        let defects = inspection::check_cut(draft, &result, members, options, settings);
        let crop = crop.then(|| {
            let ids = BTreeSet::from(members);
            result
                .model
                .joint_detail(&ids, options.overlap())
                .unwrap_or_else(|_| result.model.copy_entities(&ids))
        });
        Some(Prepared { defects, crop })
    } else {
        None
    };
    Output {
        model: result.model,
        errors: result.errors,
        prepared,
    }
}

impl BenchUpApp {
    pub(super) fn check_preview_errors(
        &mut self,
        errors: &[(u64, String)],
        affected: &BTreeSet<u64>,
    ) -> Result<(), String> {
        if errors.is_empty() {
            return Ok(());
        }
        // An existing suspended joint elsewhere must not block its repair.
        let existing = if errors.iter().any(|(id, _)| !affected.contains(id)) {
            self.joinery_geometry.source_errors(&self.doc.model)
        } else {
            &[]
        };
        let messages: Vec<_> = errors
            .iter()
            .filter(|issue| affected.contains(&issue.0) || !existing.contains(issue))
            .map(|(_, message)| message.as_str())
            .collect();
        if messages.is_empty() {
            Ok(())
        } else {
            Err(messages.join(tr!("joinery.diagnostic_separator")))
        }
    }

    pub(super) fn refresh_saved_preview(&mut self, ctx: &egui::Context, id: u64) {
        let Some(members) = self.joinery_edit_members() else {
            return;
        };
        let source = &self.doc.model;
        let settings = self.draft_settings().clone();
        let matching = &self.joinery_dialog.matching;
        if self.joinery_dialog.preview.as_ref().is_some_and(|p| {
            p.members == members
                && p.settings == settings
                && p.matching == *matching
                && p.source == *source
        }) {
            if self.joinery_dialog.pending.take().is_some() {
                let revision = self.document_revision(ctx);
                self.inspect_joint(revision);
            }
            return;
        }
        let connection = Connection {
            members,
            entry_face: None,
            operation: ConnectionOperation::Joinery(settings.clone()),
        };
        if let Some(job) = self.joinery_dialog.pending.as_ref() {
            let completed = match job.receiver.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => None,
                Ok(output) => output,
            };
            let job = self.joinery_dialog.pending.take().unwrap();
            if job.id == id
                && job.matching == *matching
                && job.source == *source
                && job.draft.connections.get(&id) == Some(&connection)
            {
                if let Some(output) = completed {
                    let result = self
                        .check_preview_errors(&output.errors, &job.affected)
                        .map(|()| {
                            let geometry = GeometryCache {
                                source: Some(job.draft),
                                result: Some(GeometryEvaluation {
                                    model: output.model,
                                    errors: output.errors,
                                }),
                                ..Default::default()
                            };
                            (id, geometry)
                        });
                    self.joinery_dialog.preview = Some(Preview {
                        prepared: output.prepared,
                        source: job.source,
                        members,
                        settings,
                        matching: job.matching,
                        extension: None,
                        result,
                    });
                    let revision = self.document_revision(ctx);
                    self.inspect_joint(revision);
                } else {
                    // A browser may disallow workers. Keep exact synchronous editing available.
                    self.refresh_joint_preview();
                }
                ctx.request_repaint();
                return;
            }
        }
        // Keep the incremental path for independent cuts and scoped edits.
        // Routing appearance and the edit context are not serialized with a model.
        let shared = source.connections.iter().any(|(&other, joint)| {
            other != id
                && matches!(joint.operation, ConnectionOperation::Joinery(_))
                && joint.members.iter().any(|member| members.contains(member))
        });
        if !shared || source.edit_context.is_some() || !source.routes.is_empty() {
            if self.refresh_joint_preview() {
                ctx.request_repaint();
            }
            return;
        }
        let mut draft = source.clone();
        let mut affected = BTreeSet::from([id]);
        replace_joint(&mut draft, id, connection, matching, &mut affected);
        let receiver = start(
            ctx.clone(),
            draft.clone(),
            id,
            self.tool == Tool::Orbit,
            &self.general_settings.language,
        );
        self.joinery_dialog.inspection = None;
        self.joinery_dialog.pending = Some(Pending {
            source: source.clone(),
            draft,
            id,
            matching: matching.clone(),
            affected,
            receiver,
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn start(
    ctx: egui::Context,
    draft: Model,
    id: u64,
    crop: bool,
    _: &str,
) -> Receiver<Option<Output>> {
    let (sender, receiver) = mpsc::channel();
    benchup_core::i18n::spawn_localized(move || {
        let output = evaluate(&draft, id, crop);
        let _ = sender.send(Some(output));
        ctx.request_repaint();
    });
    receiver
}

#[cfg(target_arch = "wasm32")]
#[eframe::wasm_bindgen::prelude::wasm_bindgen]
pub fn benchup_joint_preview(
    request: &str,
    language: &str,
) -> Result<String, wasm_bindgen::JsValue> {
    benchup_core::i18n::set_language(language);
    let (draft, id, crop): (Model, u64, bool) =
        serde_json::from_str(request).map_err(|e| e.to_string())?;
    serde_json::to_string(&evaluate(&draft, id, crop)).map_err(|e| e.to_string().into())
}

#[cfg(target_arch = "wasm32")]
fn start(
    ctx: egui::Context,
    draft: Model,
    id: u64,
    crop: bool,
    language: &str,
) -> Receiver<Option<Output>> {
    use wasm_bindgen::{JsCast, JsValue};
    let (sender, receiver) = mpsc::channel();
    let language = language.to_owned();
    wasm_bindgen_futures::spawn_local(async move {
        let output = async {
            let source = serde_json::to_string(&(draft, id, crop)).ok()?;
            let launch = js_sys::Function::new_with_args(
                "source, language, compiled",
                include_str!("joinery_worker.js"),
            );
            let promise = launch
                .call3(
                    &JsValue::NULL,
                    &source.into(),
                    &language.into(),
                    &wasm_bindgen::module(),
                )
                .ok()?
                .dyn_into::<js_sys::Promise>()
                .ok()?;
            let value = wasm_bindgen_futures::JsFuture::from(promise).await.ok()?;
            serde_json::from_str(&value.as_string()?).ok()
        }
        .await;
        let _ = sender.send(output);
        ctx.request_repaint();
    });
    receiver
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt;
    use std::time::{Duration, Instant};

    #[test]
    fn birdhouse_edits_coalesce_and_only_the_latest_validated_cut_can_be_applied() {
        let doc =
            crate::project_files::decode(include_bytes!("../../../assets/start/birdhouse.bup"))
                .unwrap();
        let mut app = BenchUpApp::with_document(doc, None, true);
        let ctx = egui::Context::default();
        // Exercise the asynchronous project preview with a joint spanning groups.
        let model = &app.doc.model;
        let id = *model
            .connections
            .iter()
            .find(|(_, c)| model.parent(c.members[0]) != model.parent(c.members[1]))
            .unwrap()
            .0;
        assert!(app.open_saved_joint(id, &ctx));
        app.set_tool(Tool::Orbit);
        let stock = app.doc.model.clone();
        let set_count = |app: &mut BenchUpApp, count| {
            app.joinery_dialog
                .saved_edit
                .as_mut()
                .unwrap()
                .settings
                .pocket_count = count;
            app.refresh_saved_preview(&ctx, id);
        };
        let status_visible = |app: &mut BenchUpApp| {
            let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(840., 720.));
            let output = ctx.run_test_ui(
                egui::RawInput {
                    screen_rect: Some(rect),
                    ..Default::default()
                },
                |ui| {
                    app.stage_view_controls(
                        ui,
                        rect,
                        Rect::from_min_size(rect.min, Vec2::splat(40.)),
                    );
                },
            );
            output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Text(t)
                if t.galley.job.text == tr!("joinery.recalculating")
                    && rect.contains_rect(t.galley.rect.translate(t.pos.to_vec2())))
            })
        };
        set_count(&mut app, 3);
        assert!(app.joinery_dialog.pending.is_some());
        status_visible(&mut app); // Size the floating controls.
        assert!(status_visible(&mut app));
        assert!(!app.apply_joint_preview(&ctx));
        for count in [4, 6, 7, 4] {
            set_count(&mut app, count);
        }
        let finish = |app: &mut BenchUpApp| {
            let start = Instant::now();
            while app.joinery_dialog.pending.is_some() {
                assert!(start.elapsed() < Duration::from_secs(30));
                std::thread::sleep(Duration::from_millis(5));
                app.refresh_saved_preview(&ctx, id);
            }
        };
        finish(&mut app);
        assert!(!status_visible(&mut app));
        let preview = app.active_joint_preview().unwrap();
        assert_eq!(preview.settings.pocket_count, 4);
        let prepared = preview.prepared.as_ref().unwrap();
        assert!(prepared.crop.is_some());
        assert!(prepared.defects.is_empty());
        let expected = preview.result.as_ref().unwrap().1.source.clone().unwrap();
        let exact = benchup_core::joinery::EvaluationCache::default().evaluate(&expected);
        assert_eq!(app.joinery_dialog.preview_model(), Some(&exact.model));
        assert_eq!(app.doc.model, stock);
        set_count(&mut app, 5);
        assert!(!app.apply_joint_preview(&ctx));
        app.revert_joint_draft(&ctx);
        assert!(!status_visible(&mut app));
        assert!(app.joinery_dialog.pending.is_none());
        assert!(app.joinery_dialog.preview.is_none());
        set_count(&mut app, 4);
        finish(&mut app);
        assert!(app.apply_joint_preview(&ctx));
        assert_eq!(app.doc.model, expected);
        assert!(app.doc.history.undo(&mut app.doc.model));
        assert_eq!(app.doc.model, stock);
    }
}
