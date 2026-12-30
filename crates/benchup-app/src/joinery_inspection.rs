//! Validate the active, assembled cut once per edit. Neither the inspection
//! crop, the camera nor the exploded pose is part of the validation input.
use super::*;
use benchup_core::joinery::{JointDefect, JointFault};

#[derive(PartialEq)]
struct Key {
    revision: u64,
    scope: Option<u64>,
    members: [u64; 2],
    settings: JointSettings,
    matching: Vec<Peer>,
    preview: bool,
    extension: Option<JoineryExtension>,
}

pub(super) struct Inspection {
    key: Key,
    defects: Vec<JointDefect>,
    detached: usize,
    needs_create_overlap: bool,
    overlay: Option<(Projection, std::sync::Arc<egui::Mesh>)>,
}

impl Inspection {
    fn message(&self) -> String {
        if self.detached > 1 {
            tr!("joinery.detached_count", count = self.detached)
        } else {
            self.defects
                .first()
                .map_or_else(String::new, |defect| match defect.fault {
                    JointFault::ReversedTee if self.needs_create_overlap => tr!(
                        "joinery.swap_and_enable_create_overlap",
                        swap = tr!("joinery.swap_first_and_second_boards"),
                        overlap = tr!("joinery.create_overlap")
                    ),
                    JointFault::NoOverlap if self.needs_create_overlap => tr!(
                        "joinery.enable_create_overlap",
                        overlap = tr!("joinery.create_overlap")
                    ),
                    fault => fault.label().to_owned(),
                })
        }
    }
}

#[derive(PartialEq)]
struct Projection {
    camera: Camera,
    rect: Rect,
    offsets: [DVec3; 2],
    opaque_detail: bool,
    limits: [Option<f64>; 3],
}

impl BenchUpApp {
    pub(super) fn inspect_joint(&mut self, revision: u64) -> Option<JointFault> {
        let members = self.joinery_edit_members()?;
        if self.joinery_dialog.pending.is_some() {
            // Do not validate the committed cuts against the pending settings.
            return None;
        }
        let preview = self
            .joinery_dialog
            .preview
            .as_ref()
            .filter(|p| p.source == self.doc.model && p.members == members && &p.settings == self.draft_settings()
                && p.extension == self.draft_extension(members));
        let key = Key {
            revision,
            scope: self.doc.model.edit_context,
            members,
            settings: self.draft_settings().clone(),
            matching: self.joinery_dialog.matching.clone(),
            preview: preview.is_some(),
            extension: preview.and_then(|p| p.extension),
        };
        if let Some(check) = &self.joinery_dialog.inspection
            && check.key == key
        {
            return check.defects.first().map(|d| d.fault);
        }
        let saved = self.saved_joint_for_pair(members);
        if preview.is_none() && saved.is_none() {
            self.joinery_dialog.inspection = None;
            return None;
        }
        self.joinery_dialog
            .orientations
            .supported(&self.doc.model, revision, members, &key.settings);
        let orientation = &self.joinery_dialog.orientations.entries[&members];
        let options = key.extension.map(JoineryExtension::options).or(orientation.stock);
        let stock = preview.and_then(|_| self.joinery_dialog.preview_stock())
            .unwrap_or(&self.doc.model);
        let evaluated = if let Some(p) = preview {
            p.result.as_ref().ok().and_then(|(_, g)| g.result.as_ref())
        } else {
            self.joinery_geometry.update(stock);
            self.joinery_geometry
                .result
                .as_ref()
                .filter(|r| !r.errors.iter().any(|(id, _)| Some(*id) == saved))
        };
        let (defects, needs_create_overlap) = if let Some((result, options)) = evaluated.zip(options) {
            let defects = preview.and_then(|p| p.prepared.as_ref())
                .map(|prepared| prepared.defects.clone())
                .unwrap_or_else(|| check_cut(stock, result, members, options, &key.settings));
            (defects, false)
        } else {
            let mut regions = orientation.stock.and_then(|stock| stock.face_contact_defect())
                .map_or_else(
                    || stock.invalid_joint_regions(members).unwrap_or_default(),
                    |contact| vec![contact],
                );
            // A proposed new joint can require the stem first even before
            // the user enables stock extension.
            let proposed_extension = if saved.is_none() {
                orientation.extension_for(key.settings.kind).map(JoineryExtension::options)
            } else {
                None
            };
            let fault = if proposed_extension.or(options)
                .is_some_and(|options| options.requires_swapped_boards(key.settings.kind))
            {
                Some(JointFault::ReversedTee)
            } else {
                // A failed cut on a usable seam does not need more overlap.
                (key.extension.is_some() || (key.settings.kind.supports_face_contact()
                    && options.is_some_and(|stock| stock.has_face_contact())))
                    .then_some(JointFault::InvalidCut)
            };
            if let Some(fault) = fault {
                for region in &mut regions {
                    region.fault = fault;
                }
            }
            (regions, proposed_extension.is_some() && key.extension.is_none())
        };
        let fault = defects.first().map(|d| d.fault);
        let count = defects
            .iter()
            .filter(|d| d.fault == JointFault::Detached)
            .count();
        self.joinery_dialog.inspection = Some(Inspection {
            key,
            defects,
            detached: count,
            needs_create_overlap,
            overlay: None,
        });
        fault
    }

    pub(super) fn defect_message(&self) -> String {
        self.joinery_dialog
            .inspection
            .as_ref()
            .map(Inspection::message)
            .unwrap_or_default()
    }

    pub(super) fn active_defect(&self, members: [u64; 2]) -> Option<&JointDefect> {
        let check = self.joinery_dialog.inspection.as_ref()?;
        if check.key.members != members {
            return None;
        }
        check.defects.first()
    }

    pub(super) fn paint_defect(
        &mut self,
        p: &egui::Painter,
        rect: Rect,
        members: [u64; 2],
        offsets: [DVec3; 2],
    ) -> Option<(Pos2, String)> {
        let check = self
            .joinery_dialog
            .inspection
            .as_mut()
            .filter(|c| c.key.members == members)?;
        let camera = &self.doc.camera;
        // Shared volumes appear once when assembled and on each affected
        // board when separated. Never stretch a region across the gap.
        let posed = check.defects.iter().flat_map(|d| {
            let first = offsets[d.member.unwrap_or(0)];
            let second = (d.member.is_none() && offsets[1] != first).then_some(offsets[1]);
            std::iter::once(first)
                .chain(second)
                .map(move |offset| (d, offset))
        });
        let mut anchors = posed.clone().filter_map(|(d, offset)| {
            camera
                .project(d.anchor + offset, dv(rect.size()))
                .map(|pt| rect.min + pv(pt))
        });
        let first = anchors.next()?;
        let point = if rect.contains(first) {
            first
        } else {
            anchors.find(|&pt| rect.contains(pt)).unwrap_or(first)
        };
        let opaque_detail = self.scene_cache.joint_pose.is_some() && !self.doc.display.x_ray;
        let projection = Projection {
            camera: camera.clone(),
            rect,
            offsets,
            opaque_detail,
            limits: self.doc.display.section_limits(),
        };
        if let Some((previous, mesh)) = &check.overlay
            && *previous == projection
        {
            p.add(egui::Shape::Mesh(mesh.clone()));
            return Some((point, check.message()));
        }
        let view = camera.view(dv(rect.size()));
        let project = |triangle: [DVec3; 3], offset: DVec3, draw: &mut dyn FnMut([DVec3; 3])| {
            let (poly, len) = self
                .doc
                .display
                .section_triangle(triangle.map(|p| p + offset));
            for i in 1..len.saturating_sub(1) {
                view.for_each_triangle_depth([poly[0], poly[i], poly[i + 1]], &mut *draw);
            }
        };
        // The egui overlay cannot read the scene depth buffer. Reuse the
        // renderer's visibility mask only on the two cropped, cached boards.
        // See inside ignores healthy stock but masks the fragments against
        // one another so their translucent red tint is applied only once.
        let mut mask = renderer::Occlusion::default();
        if opaque_detail
            && check.detached > 0
            && let Some(pose) = self.scene_cache.joint_pose
        {
            for (id, face) in self.render_face_cache.iter() {
                let Some(owner) = self.render_entity_cache.parent(id) else {
                    continue;
                };
                let Some(member) = pose.members.iter().position(|&m| m == owner) else {
                    continue;
                };
                for &triangle in &face.triangles {
                    project(triangle, pose.offsets()[member], &mut |t| mask.insert(t));
                }
            }
        } else if check.detached > 0 {
            for (defect, offset) in posed
                .clone()
                .filter(|(d, _)| d.fault == JointFault::Detached)
            {
                for &triangle in &defect.triangles {
                    project(triangle, offset, &mut |t| mask.insert(t));
                }
            }
        }
        let mut mesh = egui::Mesh::default();
        let red = Color32::from_rgba_unmultiplied(237, 45, 27, 108);
        for (defect, offset) in posed {
            for &triangle in &defect.triangles {
                project(triangle, offset, &mut |triangle| {
                    let mut draw = |polygon: &[DVec2]| {
                        let index = mesh.vertices.len() as u32;
                        for &point in polygon {
                            mesh.colored_vertex(rect.min + pv(point), red);
                        }
                        for i in 1..(polygon.len() as u32).saturating_sub(1) {
                            mesh.add_triangle(index, index + i, index + i + 1);
                        }
                    };
                    if defect.fault == JointFault::Detached {
                        for polygon in mask.visible_triangle(triangle) {
                            draw(&polygon);
                        }
                    } else {
                        draw(&triangle.map(DVec3::truncate));
                    }
                });
            }
        }
        let mesh = std::sync::Arc::new(mesh);
        p.add(egui::Shape::Mesh(mesh.clone()));
        check.overlay = Some((projection, mesh));
        Some((point, check.message()))
    }
}

pub(super) fn check_cut(
    stock: &Model,
    result: &GeometryEvaluation,
    members: [u64; 2],
    options: benchup_core::joinery::JoineryOptions,
    settings: &JointSettings,
) -> Vec<JointDefect> {
    let mut defects = result.model.joint_defects(stock, members, options.overlap(), settings)
        .unwrap_or_default();
    adjacent_interference(stock, result, members, settings.kind, &mut defects);
    defects
}

fn adjacent_interference(
    stock: &Model,
    result: &GeometryEvaluation,
    members: [u64; 2],
    kind: JointKind,
    defects: &mut Vec<JointDefect>,
) {
    for index in 0..2 {
        let [first, receiver] = [members[index], members[1 - index]];
        for other in adjoining_boards(stock, [first, receiver]) {
            let Some((id, joint)) = stock.connections.iter().find(|(_, c)| {
                c.members.contains(&other)
                    && c.members.contains(&receiver)
                    && matches!(c.operation, ConnectionOperation::Joinery(_))
            }) else {
                continue;
            };
            if result.errors.iter().any(|(invalid, _)| invalid == id) {
                continue;
            }
            if let Ok(Some(mut issue)) = result
                .model
                .joint_interference(stock, first, other, receiver)
            {
                issue.member = Some(index);
                if index == 0
                    && kind == JointKind::MortiseTenon
                    && joint.members[0] == other
                    && matches!(&joint.operation, ConnectionOperation::Joinery(s) if s.kind == JointKind::MortiseTenon)
                {
                    issue.fault = JointFault::TenonsCollide;
                }
                defects.push(issue);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::fixture;
    use super::*;
    use crate::test_ui::ContextExt;

    fn covered(mesh: &egui::Mesh, point: Pos2) -> bool {
        mesh.indices.chunks_exact(3).any(|indices| {
            let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[indices[i] as usize].pos - point);
            let cross = |u: Vec2, v: Vec2| u.x * v.y - u.y * v.x;
            if cross(b - a, c - a).abs() < 1e-6 {
                return false;
            }
            let sides = [cross(a, b), cross(b, c), cross(c, a)];
            sides.iter().all(|&d| d >= 0.) || sides.iter().all(|&d| d <= 0.)
        })
    }

    #[test]
    fn four_detached_fingers_follow_both_owners_with_one_badge() {
        for saved in [false, true] {
            let (mut app, ctx, members) = fixture();
            let invalid = JointSettings {
                kind: JointKind::Finger,
                depth_axis: 2,
                width_axis: 0,
                fingers: 3,
                ..Default::default()
            };
            if saved {
                app.doc
                    .model
                    .add_connection(Connection {
                        members,
                        entry_face: None,
                        operation: ConnectionOperation::Joinery(invalid),
                    })
                    .unwrap();
            } else {
                app.joinery.settings = invalid;
            }
            let stock = app.doc.model.clone();
            let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000., 800.));
            app.viewport = rect;
            app.open_joinery(&ctx);
            if !saved {
                app.refresh_joint_preview();
                app.focus_stage_joint(&ctx);
            }
            app.view_transition = None;
            app.doc.camera.projection = benchup_core::Projection::Parallel;
            app.doc.camera.target = DVec3::new(0.275, 0.05, 0.02);
            app.doc.camera.distance = 0.4;
            app.doc.camera.yaw = std::f64::consts::FRAC_PI_2;
            app.doc.camera.pitch = 0.;
            for x_ray in [false, true] {
                app.doc.display.x_ray = x_ray;
                for t in [0., 0.35, 1., 0.6, 0.] {
                    app.joinery_dialog.separation = t;
                    let output = ctx.run_test_ui(
                        egui::RawInput {
                            screen_rect: Some(rect),
                            ..Default::default()
                        },
                        |ui| {
                            app.paint_scene(ui, rect);
                            app.stage_joint_labels(ui, rect);
                        },
                    );
                    let message = tr!("joinery.detached_count", count = 4);
                    let badges = output.shapes.iter().filter(|s| {
                        matches!(&s.shape, egui::Shape::Text(text) if text.galley.job.text == message)
                    });
                    assert_eq!(badges.count(), 1);
                    let inspection = app.joinery_dialog.inspection.as_ref().unwrap();
                    assert_eq!(inspection.detached, 4);
                    let offsets = app.scene_cache.detail_pose.unwrap().1.offsets();
                    let mesh = &inspection.overlay.as_ref().unwrap().1;
                    let projected =
                        |p| rect.min + pv(app.doc.camera.project(p, dv(rect.size())).unwrap());
                    for d in &inspection.defects {
                        assert!(
                            covered(mesh, projected(d.anchor + offsets[d.member.unwrap()])),
                            "{saved} {x_ray} {t} {:?}",
                            d.anchor
                        );
                        if t == 1. {
                            assert!(!covered(
                                mesh,
                                projected(d.anchor - offsets[d.member.unwrap()])
                            ));
                        }
                    }
                    for (i, x) in [0.254, 0.296].into_iter().enumerate() {
                        assert!(
                            !covered(mesh, projected(DVec3::new(x, 0.05, 0.02) + offsets[i])),
                            "healthy stock"
                        );
                    }
                    assert_eq!(app.doc.model, stock);
                    assert_eq!(app.selected, BTreeSet::from(members));
                }
            }
        }
    }
}
