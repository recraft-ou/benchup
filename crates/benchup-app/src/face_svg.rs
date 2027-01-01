//! Full-size templates in the local frame of each face, seen from outside.
use super::*;
use benchup_core::{
    Face,
    faces::{self, Plane},
    tr,
};
use i_overlay::{
    core::{fill_rule::FillRule, overlay_rule::OverlayRule},
    float::single::SingleFloatOverlay,
};
use std::{
    fmt::Write,
    io::{Cursor, Write as _},
};

#[derive(Clone, Copy)]
pub(super) enum Target {
    Stock(u64),
    // Generated IDs differ between cached viewport and full evaluations.
    Cut {
        board: u64,
        point: DVec3,
        normal: DVec3,
    },
}

fn face_at(model: &Model, board: u64, point: DVec3, normal: DVec3) -> Option<&Face> {
    model
        .objects
        .get(&board)?
        .entities
        .iter()
        .filter_map(|id| model.faces.get(id))
        .find(|face| {
            model.face_contains(face, point, true)
                && faces::plane(model, &face.vertices)
                    .is_some_and(|p| p.normal.cross(normal).length() < 1e-6)
        })
}

impl BenchUpApp {
    pub(super) fn svg_context_face(
        &self,
        pos: Pos2,
        hit: crate::picking::PickHit,
    ) -> Option<(u64, Target)> {
        let source = &self.doc.model;
        if self.main_section != MainSection::Design || !source.objects.contains_key(&hit.target) {
            return None;
        }
        let target = if source.faces.contains_key(&hit.primitive) {
            Target::Stock(hit.primitive)
        } else {
            if source.contains_entity(&hit.primitive) || !source.has_machining() {
                return None;
            }
            let view = &self.joinery_geometry.result.as_ref()?.model;
            let face = view.faces.get(&hit.primitive)?;
            let board = view.parent(face.id)?;
            let ray = self
                .doc
                .camera
                .ray(dv(pos - self.viewport.min), dv(self.viewport.size()));
            let (_, point) = view.face_hit(face, ray)?;
            let normal = faces::plane(view, &face.vertices)?.normal;
            // Recover the entire stock face even when a dado split it in two.
            match face_at(source, board, point, normal) {
                Some(face) => Target::Stock(face.id),
                None => Target::Cut {
                    board,
                    point,
                    normal,
                },
            }
        };
        Some((hit.target, target))
    }

    pub(super) fn face_svg_menu(&mut self, ui: &mut egui::Ui) {
        if self.main_section != MainSection::Design {
            return;
        }
        let mut targets: Vec<_> = self
            .selected
            .iter()
            .filter(|id| self.doc.model.faces.contains_key(id))
            .map(|&id| Target::Stock(id))
            .collect();
        if targets.is_empty() {
            let Some((owner, target)) = self.context_face else {
                return;
            };
            if self.context_position.is_none() || !self.selected.contains(&owner) {
                return;
            }
            targets.push(target);
        }
        ui.separator();
        let button = Self::menu_item_button(ui, title(targets.len()), Some("export"));
        if ui
            .add_enabled(!self.project.blocked(), button)
            .menu_activated()
        {
            ui.close();
            self.context_position = None;
            self.context_face = None;
            match outlines(&self.doc.model, &targets) {
                Ok(items) if items.len() == 1 => self.save_face_svg(ui.ctx(), &items),
                Ok(items) => self.project.face_svg_dialog = Some(items),
                Err(error) => self.project.error = Some(error),
            }
        }
    }

    pub(super) fn face_svg_window(&mut self, ctx: &egui::Context) {
        if self.project.face_svg_dialog.is_none() {
            return;
        }
        let mut export = false;
        let response = Modal::new("face_svg", 420.).show(ctx, |modal| {
            modal.header(|ui| {
                ui.text_heading(tr!("face_svg.multiple"));
            });
            modal.body(|ui| {
                ui.text_label(tr!("export_scale.actual_size"));
                ui.radio_value(
                    &mut self.project.face_svg_separate,
                    false,
                    tr!("face_svg.combined"),
                );
                ui.radio_value(
                    &mut self.project.face_svg_separate,
                    true,
                    tr!("face_svg.separate"),
                );
            });
            modal.footer(|ui| {
                if ui.button(tr!("common.cancel")).clicked() {
                    ui.close();
                }
                if primary_button(ui, tr!("app.export"), true).clicked() {
                    export = true;
                    ui.close();
                }
            });
        });
        if export || response.should_close() {
            let items = self.project.face_svg_dialog.take().unwrap();
            if export && !self.project.blocked() {
                self.save_face_svg(ctx, &items);
            }
        }
    }

    fn save_face_svg(&mut self, ctx: &egui::Context, items: &[Outline]) {
        let separate = items.len() > 1 && self.project.face_svg_separate;
        let bytes = if separate {
            match archive(items) {
                Ok(bytes) => bytes,
                Err(error) => {
                    self.project.error = Some(error.to_string());
                    return;
                }
            }
        } else {
            svg(items).into_bytes()
        };
        let name = if items.len() == 1 {
            format!("{}-face-{}", self.doc.name, items[0].id)
        } else {
            format!("{}-faces", self.doc.name)
        };
        self.project.operation = projects::Operation::Export;
        self.project.pending = Some(crate::project_files::export_vectors(
            ctx,
            &name,
            bytes,
            title(items.len()),
            separate,
        ));
    }
}

fn title(count: usize) -> &'static str {
    if count == 1 {
        tr!("face_svg.single")
    } else {
        tr!("face_svg.multiple")
    }
}

type Ring = Vec<[f64; 2]>;

pub(super) struct Outline {
    id: u64,
    rings: Vec<Ring>,
    size: DVec2,
}

fn project(model: &Model, face: &Face, plane: Plane) -> Vec<Ring> {
    std::iter::once(&face.vertices)
        .chain(&face.holes)
        .map(|ring| {
            ring.iter()
                .map(|id| {
                    let p = plane.project(model.vertices[id].position) * 1000.;
                    [p.x, -p.y]
                })
                .collect()
        })
        .collect()
}

fn machined_rings(
    model: &Model,
    candidates: &BTreeSet<u64>,
    plane: Plane,
    mut exposed: Vec<Ring>,
) -> Vec<Ring> {
    const TOL: f64 = 1e-6;
    let mut layers = Vec::new();
    for face in candidates.iter().filter_map(|id| model.faces.get(id)) {
        let depth = |id: &u64| (plane.origin - model.vertices[id].position).dot(plane.normal);
        let z = depth(&face.vertices[0]);
        if z < -TOL || !face.vertices.iter().all(|v| (depth(v) - z).abs() < TOL) {
            continue;
        }
        let rings = project(model, face, plane);
        // The solid kernel winds outer boundaries outwards. SVG's downward
        // Y makes a front-facing loop clockwise in numerical coordinates.
        let outer = &rings[0];
        let area: f64 = outer
            .iter()
            .zip(outer.iter().cycle().skip(1))
            .map(|(a, b)| a[0] * b[1] - a[1] * b[0])
            .sum();
        if area < 0. {
            layers.push((z, rings));
        }
    }
    layers.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut output = Vec::new();
    let mut layers = layers.as_slice();
    while let Some((z, _)) = layers.first() {
        let end = layers.partition_point(|(d, _)| d - z < TOL);
        let (level, rest) = layers.split_at(end);
        layers = rest;
        let surface: Vec<_> = level
            .iter()
            .flat_map(|(_, rings)| rings.iter().cloned())
            .collect();
        if output.is_empty() {
            // The shallowest surviving surface supplies the perimeter,
            // including shoulders and the two banks of an open groove.
            output = exposed
                .overlay(&surface, OverlayRule::Intersect, FillRule::EvenOdd)
                .into_iter()
                .flatten()
                .collect();
        } else {
            // Dowel holes can open on a recessed rebate. Keep only actual
            // openings, never a second outline around a pocket floor.
            for hole in level.iter().flat_map(|(_, rings)| &rings[1..]) {
                if hole
                    .overlay(&exposed, OverlayRule::Difference, FillRule::EvenOdd)
                    .is_empty()
                {
                    output.push(hole.clone());
                }
            }
        }
        if layers.is_empty() {
            break;
        }
        exposed = exposed
            .overlay(&surface, OverlayRule::Difference, FillRule::EvenOdd)
            .into_iter()
            .flatten()
            .collect();
        if exposed.is_empty() {
            break;
        }
    }
    output
}

fn outline(source: &Model, machined: &Model, face: &Face) -> Option<Outline> {
    let id = face.id;
    let plane = faces::outward_plane(source, face)?;
    let mut rings = project(source, face, plane);
    if !machined.faces.contains_key(&id) {
        // CSG may replace every ID, split one face or merge neighbouring
        // coplanar faces. Intersect only this occurrence's remaining surface
        // with the original footprint. Even-odd also cancels interior seams.
        let loose;
        let candidates = match source.parent(id) {
            Some(board) => &machined.objects.get(&board)?.entities,
            None => {
                // A routed loose body has no group ID. A merged surface
                // may be recorded against an adjacent source face.
                loose = source
                    .solid_entities(id)
                    .ok()?
                    .iter()
                    .filter_map(|face| machined.routing_appearance.by_source.get(face))
                    .flatten()
                    .copied()
                    .collect();
                &loose
            }
        };
        rings = machined_rings(machined, candidates, plane, rings);
    }
    let mut low = DVec2::splat(f64::INFINITY);
    let mut high = DVec2::splat(f64::NEG_INFINITY);
    for &p in rings.iter().flatten() {
        let p = DVec2::from_array(p);
        low = low.min(p);
        high = high.max(p);
    }
    let size = high - low;
    if !size.is_finite() || size.min_element() <= 0. {
        return None;
    }
    for p in rings.iter_mut().flatten() {
        *p = (DVec2::from_array(*p) - low).to_array();
    }
    Some(Outline { id, rings, size })
}

fn outlines(source: &Model, targets: &[Target]) -> Result<Vec<Outline>, String> {
    // Editing a part suspends its joints in the viewport only. Evaluate all
    // neighbours, then restrict output to the requested faces.
    let evaluation = source.has_machining().then(|| source.evaluate_joinery());
    let machined = evaluation.as_ref().map_or(source, |e| &e.model);
    targets
        .iter()
        .map(|&target| {
            let (model, face) = match target {
                Target::Stock(id) => (
                    source,
                    source
                        .faces
                        .get(&id)
                        .ok_or_else(|| tr!("face_svg.unavailable", id = id))?,
                ),
                Target::Cut {
                    board,
                    point,
                    normal,
                } => (
                    machined,
                    face_at(machined, board, point, normal)
                        .ok_or_else(|| tr!("face_svg.unavailable", id = board))?,
                ),
            };
            let owner = model.parent(face.id);
            for (id, error) in evaluation.iter().flat_map(|e| &e.errors) {
                if source.routes.contains_key(id)
                    && source.route_board(*id) == owner
                    && (owner.is_some()
                        || source
                            .route_entities(*id)
                            .is_ok_and(|body| body.contains(&face.id)))
                {
                    return Err(tr!("router.suspended", id = id, error = error));
                }
                if source
                    .connections
                    .get(id)
                    .is_some_and(|c| owner.is_some_and(|board| c.members.contains(&board)))
                {
                    return Err(tr!("projects.wood_joint", id = id, error = error));
                }
            }
            outline(model, machined, face).ok_or_else(|| tr!("face_svg.unavailable", id = face.id))
        })
        .collect()
}

fn svg(items: &[Outline]) -> String {
    const GAP_MM: f64 = 10.;
    let width = items.iter().map(|o| o.size.x).sum::<f64>() + GAP_MM * (items.len() - 1) as f64;
    let height = items.iter().map(|o| o.size.y).fold(0., f64::max);
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width:.6}mm" height="{height:.6}mm" viewBox="0 0 {width:.6} {height:.6}" fill="none" stroke="black" stroke-width="0.1">"#
    );
    let mut offset = 0.;
    for item in items {
        writeln!(svg, "<g id=\"face-{}\">", item.id).unwrap();
        for ring in &item.rings {
            svg.push_str("<path d=\"");
            for (index, [x, y]) in ring.iter().enumerate() {
                write!(
                    svg,
                    "{}{:.6} {y:.6} ",
                    if index == 0 { "M" } else { "L" },
                    x + offset
                )
                .unwrap();
            }
            svg.push_str("Z\"/>\n");
        }
        svg.push_str("</g>\n");
        offset += item.size.x + GAP_MM;
    }
    svg.push_str("</svg>\n");
    svg
}

fn archive(items: &[Outline]) -> zip::result::ZipResult<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for item in items {
        zip.start_file(
            format!("face-{}.svg", item.id),
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )?;
        zip.write_all(svg(std::slice::from_ref(item)).as_bytes())?;
    }
    Ok(zip.finish()?.into_inner())
}

#[cfg(test)]
#[path = "face_svg_tests.rs"]
mod tests;
