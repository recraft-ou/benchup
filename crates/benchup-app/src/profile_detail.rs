//! Extrude the same contours as the cutter. The CNC renderer retains the
//! triangles while orbiting and resolves visibility on both sides of the joint.
use super::*;
use crate::renderer::cnc_view::{self, Assembly, ProfileTriangle};

#[derive(Default)]
pub(super) struct Detail {
    cache: Option<(Settings, f32, Arc<Assembly>)>,
}

impl Detail {
    pub(super) fn show(
        &mut self,
        ui: &egui::Ui,
        response: egui::Response,
        s: &Settings,
        lib: &mut Library,
        speed: f64,
    ) {
        let rect = response.rect;
        let gap = if paired(s) { lib.gap } else { 0. };
        if self
            .cache
            .as_ref()
            .is_none_or(|(settings, g, _)| settings != s || *g != gap)
        {
            let Some(mesh) = mesh(s, gap as f64) else {
                return;
            };
            self.cache = Some((s.clone(), gap, Assembly::profile(mesh)));
        }
        let mut viewport = rect.shrink(6.);
        viewport.max.y -= 26.;
        let size = dv(viewport.size());
        if response.double_clicked() {
            lib.angles = None;
        }
        let mut camera = cnc_view::camera(lib.angles.or(Some([-1.12, 0.52])), size);
        if response.dragged() {
            camera.orbit(dv(response.drag_delta()) * 1.7 * speed);
            lib.angles = Some([camera.yaw, camera.pitch]);
        }
        let cursor = if response.dragged() {
            egui::CursorIcon::Grabbing
        } else {
            egui::CursorIcon::Grab
        };
        response.on_hover_and_drag_cursor(cursor);
        let view = camera.view_with_clip_planes(size, 0.01, camera.distance + 2.);
        self.cache
            .as_ref()
            .unwrap()
            .2
            .paint(ui, viewport, &view, Vec::new(), 0., Some(usize::from(cope(s))));
        ui.painter().text(
            rect.center_bottom() - egui::vec2(0., 18.),
            Align2::CENTER_CENTER,
            tr!("bits.orbit"),
            semibold(12.),
            Palette::for_ui(ui).muted,
        );
    }
}

pub(super) fn mesh(s: &Settings, gap: f64) -> Option<Vec<ProfileTriangle>> {
    let left = contour(s, false).ok()?;
    let h = stock(s);
    let depth = left.iter().map(|v| v.x).fold(0., f64::max);
    let run = (h * 1.45).max(depth * 1.65);
    let pair = paired(s);
    let half_gap = gap * h * 0.725;
    let extent = if pair { run + half_gap } else { run * 0.5 };
    let sweep = h * 0.78;
    let radius = DVec3::new(extent, sweep, h * 0.5).length();
    let mut triangles = vec![];
    for part in 0..=u32::from(pair) {
        let right = part == 1;
        let mut path = if right {
            contour(s, true).ok()?
        } else {
            left.clone()
        };
        for v in &mut path {
            v.x = if right {
                half_gap - depth + v.x
            } else if pair {
                -half_gap - v.x
            } else {
                extent - v.x
            };
        }
        let far = if right { extent } else { -extent };
        let cut = path.len() - 1;
        path.extend([DVec2::new(far, h), DVec2::new(far, 0.)]);
        let n = path.len();
        let point = |i: usize, y: f64| DVec3::new(path[i].x, y, h * 0.5 - path[i].y) / radius;
        let coords: Vec<_> = path.iter().flat_map(|v| v.to_array()).collect();
        let indices = earcutr::earcut(&coords, &[], 2).ok()?;
        // Each bit marks the edge opposite one vertex. Keep triangulation
        // diagonals hidden and distinguish the machined rim from stock edges.
        for ids in indices.chunks_exact(3) {
            let mut outline = 0;
            for i in 0..3 {
                let (a, b) = (ids[(i + 1) % 3], ids[(i + 2) % 3]);
                if a.abs_diff(b) == 1 || a.abs_diff(b) == n - 1 {
                    outline |= (if a.max(b) <= cut { 9 } else { 1 }) << i;
                }
            }
            for y in [-sweep, sweep] {
                triangles.push(ProfileTriangle {
                    vertices: [ids[0], ids[1], ids[2]].map(|i| point(i, y)),
                    part,
                    outline,
                });
            }
        }
        for i in 0..n {
            let j = (i + 1) % n;
            let a = point(i, -sweep);
            let b = point(j, -sweep);
            let c = point(j, sweep);
            let d = point(i, sweep);
            let rim = if i < cut { 9 } else { 1 };
            let incoming = path[i] - path[(i + n - 1) % n];
            let outgoing = path[j] - path[i];
            let corner = incoming.angle_to(outgoing).abs() > 0.32;
            triangles.push(ProfileTriangle {
                vertices: [a, b, c],
                part,
                outline: rim << 2,
            });
            triangles.push(ProfileTriangle {
                vertices: [a, c, d],
                part,
                outline: rim | if corner { 2 } else { 0 },
            });
        }
    }
    Some(triangles)
}
