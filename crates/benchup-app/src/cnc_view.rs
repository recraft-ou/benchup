//! Small orthographic assembly view. Only camera and selection change while
//! orbiting. Both the depth pass and pointer rays use the same centered mesh.
use super::*;
use crate::app::surface_appearance::Materials;
use benchup_core::{Projection, Ray};
use resident::SurfaceVertex;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Point {
    xyz: [f32; 3],
    part: u32,
    outline: u32,
    color: [u8; 4],
    tag: [u8; 4],
    surface: SurfaceVertex,
    exploded: [f32; 3],
}

/// Material bits carried alongside the outline and motion flags in the vertex buffer.
#[derive(Clone, Copy)]
pub(crate) enum Finish {
    Steel = 16,
    Brass = 64,
    Black = 128,
    Preview = 256,
}

#[derive(Default)]
pub(crate) struct Geometry {
    pub faces: Vec<u64>,
    pub hardware: Vec<([DVec3; 8], Finish, Option<u64>)>,
    pub moving: bool,
}
// Each hardware block contributes two triangles on each of six faces.
const BLOCK_VERTICES: usize = 6 * 2 * 3;

pub(crate) struct AssemblyView<'a> {
    pub path: bool,
    pub display: &'a benchup_core::DisplaySettings,
    pub hide_moving: bool,
    pub interact_hover: Option<usize>,
    pub highlighted_fitting: Option<u64>,
    pub camera: &'a Camera,
}

pub(crate) struct SurfaceHit {
    pub body: usize,
    pub point: DVec3,
    pub hardware: Option<usize>,
}

struct Body {
    // Assembly boards are drawn by Design. Keep only their positions here
    // for the shared nearest-hit test against the hardware triangles.
    board_triangles: Vec<[[f32; 3]; 3]>,
    offset: DVec3,
    hardware_start: usize,
    moving: bool,
    range: std::ops::Range<usize>,
    lo: DVec3,
    hi: DVec3,
}

/// The product can also appear inside Settings over a placement preview.
#[derive(Clone, Copy, PartialEq)]
#[repr(u32)]
pub(crate) enum PreviewLayer {
    Boards = 2,
    Product = 3,
    Fitting = 4,
    Profile = 5,
}
impl PreviewLayer {
    fn projection(self, view: &CameraView) -> glam::DMat4 {
        // Keep the modal in front of the workspace. The fitting shares the
        // boards' depth interval so each fragment tests against the wood.
        let near = if self == Self::Product { 0. } else { 2e-5 };
        glam::DMat4::from_translation(DVec3::Z * near)
            * glam::DMat4::from_scale(DVec3::new(1., 1., 1e-5))
            * view.matrix()
    }
}

pub(crate) struct ProfileTriangle {
    pub vertices: [DVec3; 3],
    pub part: u32,
    // Three bits for visible edges, three for highlighted cut edges.
    pub outline: u32,
}

pub(crate) struct Assembly {
    pub(crate) center: DVec3,
    pub(crate) radius: f64,
    points: Vec<Point>,
    bodies: Vec<Body>,
    spread: f64,
    selected: OnceLock<(wgpu::Buffer, std::sync::Mutex<Vec<usize>>)>,
    fitting_bits: std::collections::BTreeMap<u64, u32>,
    buffer: OnceLock<wgpu::Buffer>,
    uniform: OnceLock<(wgpu::Buffer, wgpu::BindGroup)>,
}

impl Assembly {
    pub(crate) fn new(model: &Model, parts: &[crate::cutting_plan::cnc::Part]) -> Arc<Self> {
        let geometry: Vec<_> = parts
            .iter()
            .map(|part| Geometry {
                faces: part.evaluated_faces.iter().copied().collect(),
                ..Default::default()
            })
            .collect();
        let mut scene = Self::build(model, &geometry, &[]);
        Arc::get_mut(&mut scene).unwrap().prepare_explosion();
        scene
    }

    fn prepare_explosion(&mut self) {
        let bodies = &mut self.bodies;
        let points = &mut self.points;
        // Retain both endpoints. Every point in a body gets the same
        // translation. A single scale keeps the exploded set inside the orbit.
        let mut spread = 1.0_f64;
        for body in bodies.iter_mut().filter(|b| !b.range.is_empty()) {
            let center = (body.lo + body.hi) * 0.5;
            body.offset = center * 0.65 + center.normalize_or_zero() * 0.12;
            for point in &points[body.range.clone()] {
                let p = DVec3::from_array(point.xyz.map(f64::from));
                spread = spread.max((p + body.offset).length());
            }
        }
        for body in bodies {
            for point in &mut points[body.range.clone()] {
                let p = DVec3::from_array(point.xyz.map(f64::from));
                point.exploded = ((p + body.offset) / spread).as_vec3().to_array();
            }
        }
        self.spread = spread;
    }
    pub(crate) fn build(model: &Model, parts: &[Geometry], path: &[[DVec3; 2]]) -> Arc<Self> {
        Self::build_with_surfaces(model, parts, path, None)
    }

    pub(crate) fn build_with_surfaces(
        model: &Model,
        parts: &[Geometry],
        path: &[[DVec3; 2]],
        catalog: Option<&Catalog>,
    ) -> Arc<Self> {
        Self::build_geometry(model, parts, path, catalog, None)
    }

    pub(crate) fn hardware(
        model: &Model,
        parts: &[Geometry],
        path: &[[DVec3; 2]],
        faces: &FaceCache,
    ) -> Arc<Self> {
        Self::build_geometry(model, parts, path, None, Some(faces))
    }

    fn build_geometry(
        model: &Model,
        parts: &[Geometry],
        path: &[[DVec3; 2]],
        catalog: Option<&Catalog>,
        pick_faces: Option<&FaceCache>,
    ) -> Arc<Self> {
        // Use the same evaluated triangles, material coordinates and grain
        // anchors as Design. Only the pose uniform changes during movement.
        let mut entities = EntityCache::default();
        let mut faces = FaceCache::default();
        if catalog.is_some() {
            entities.update(model);
            faces.update(model);
        }
        let mut materials = Materials::new(model, &entities, catalog);
        let display = benchup_core::DisplaySettings {
            face_style: benchup_core::FaceStyle::Materials,
            ..Default::default()
        };
        let rgba = |rgb: Option<[u8; 3]>| rgb.map_or([0; 4], |[r, g, b]| [r, g, b, 255]);
        let mut points = Vec::new();
        let mut bodies = Vec::new();
        let mut fitting_bits = std::collections::BTreeMap::new();
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = -lo;
        for part in parts {
            for id in &part.faces {
                let face = &model.faces[id];
                for id in &face.vertices {
                    if let Some(v) = model.vertices.get(id) {
                        lo = lo.min(v.position);
                        hi = hi.max(v.position);
                    }
                }
            }
            bodies.push(Body {
                board_triangles: Vec::new(),
                offset: DVec3::ZERO,
                moving: part.moving,
                hardware_start: 0,
                range: 0..0,
                lo: DVec3::splat(f64::INFINITY),
                hi: DVec3::splat(f64::NEG_INFINITY),
            });
        }
        if !lo.is_finite() {
            for point in parts
                .iter()
                .flat_map(|p| p.hardware.iter().flat_map(|(corners, ..)| corners))
            {
                lo = lo.min(*point);
                hi = hi.max(*point);
            }
        }
        let center = if lo.is_finite() {
            (lo + hi) * 0.5
        } else {
            DVec3::ZERO
        };
        let radius = (hi - center).length().max(1e-9);
        for (i, (part, body)) in parts.iter().zip(&mut bodies).enumerate() {
            body.range.start = points.len();
            for id in &part.faces {
                if let Some(cache) = pick_faces {
                    for triangle in &cache.get(*id).triangles {
                        body.board_triangles.push(triangle.map(|p| {
                            let p = (p - center) / radius;
                            body.lo = body.lo.min(p);
                            body.hi = body.hi.max(p);
                            p.as_vec3().to_array()
                        }));
                    }
                    continue;
                }
                let raw;
                let (triangles, finish, color, tag, direction) = if catalog.is_some() {
                    let cached = faces.get(*id);
                    let (finish, color) = materials.appearance(*id, &display, true);
                    (
                        cached.triangles.as_slice(),
                        finish,
                        rgba(color),
                        rgba(entities.get(*id).tag_color),
                        cached.grain_direction(model, &entities, *id),
                    )
                } else {
                    raw = model.face_triangles(&model.faces[id]);
                    (raw.as_slice(), None, [0; 4], [0; 4], None)
                };
                // Only edges used once belong to a face boundary. Keep the
                // triangulation diagonals out of the shaded preview.
                let edge = |t: &[DVec3; 3], j: usize| {
                    let a = t[(j + 1) % 3].to_array().map(f64::to_bits);
                    let b = t[(j + 2) % 3].to_array().map(f64::to_bits);
                    (a.min(b), a.max(b))
                };
                let mut boundary = std::collections::HashSet::new();
                for t in triangles {
                    for j in 0..3 {
                        let key = edge(t, j);
                        if !boundary.insert(key) {
                            boundary.remove(&key);
                        }
                    }
                }
                for &t in triangles {
                    let outline = (0..3).fold(0, |bits, j| {
                        bits | ((boundary.contains(&edge(&t, j)) as u32) << j)
                    });
                    for p in t {
                        let surface = SurfaceVertex::at(p, finish, direction);
                        let p = (p - center) / radius;
                        body.lo = body.lo.min(p);
                        body.hi = body.hi.max(p);
                        points.push(Point {
                            xyz: p.as_vec3().to_array(),
                            part: i as u32,
                            outline: outline | if part.moving { 8 } else { 0 },
                            color,
                            tag,
                            surface,
                            exploded: [0.; 3],
                        });
                    }
                }
            }
            body.hardware_start = points.len();
            for (corners, finish, fitting) in &part.hardware {
                // Bits 0..8 encode edges, motion and material. Use a compact
                // scene-local ID above them so hovering only changes a uniform.
                let bits = fitting.map_or(0, |id| {
                    let next = (fitting_bits.len() as u32 + 1) << 9;
                    *fitting_bits.entry(id).or_insert(next)
                });
                for [a, b, c, d] in [
                    [0, 1, 3, 2],
                    [4, 5, 7, 6],
                    [0, 1, 5, 4],
                    [2, 3, 7, 6],
                    [0, 2, 6, 4],
                    [1, 3, 7, 5],
                ] {
                    for [x, y, z] in [[a, b, c], [c, d, a]] {
                        for j in [x, y, z] {
                            let p = (corners[j] - center) / radius;
                            body.lo = body.lo.min(p);
                            body.hi = body.hi.max(p);
                            points.push(Point {
                                xyz: p.as_vec3().to_array(),
                                part: i as u32,
                                outline: bits
                                    | 5
                                    | *finish as u32
                                    | if part.moving { 8 } else { 0 },
                                ..bytemuck::Zeroable::zeroed()
                            });
                        }
                    }
                }
            }
            body.range.end = points.len();
        }
        for &[a, b] in path {
            // Crossed ribbons keep the trajectory visible edge-on and when a
            // lid starts its travel with a nearly vertical tangent.
            let tangent = (b - a).normalize_or_zero();
            if tangent == DVec3::ZERO {
                continue;
            }
            let normal = tangent.any_orthonormal_vector();
            for n in [normal, tangent.cross(normal)] {
                let n = n * radius * 0.0036;
                for v in [a - n, a + n, b + n, b + n, b - n, a - n] {
                    points.push(Point {
                        xyz: ((v - center) / radius).as_vec3().to_array(),
                        part: u32::MAX,
                        outline: 32,
                        ..bytemuck::Zeroable::zeroed()
                    });
                }
            }
        }
        Arc::new(Self {
            spread: 1.,
            selected: OnceLock::new(),
            center,
            radius,
            points,
            bodies,
            fitting_bits,
            buffer: OnceLock::new(),
            uniform: OnceLock::new(),
        })
    }

    pub(crate) fn profile(triangles: Vec<ProfileTriangle>) -> Arc<Self> {
        let points = triangles
            .into_iter()
            .flat_map(|t| {
                t.vertices.map(|p| Point {
                    xyz: p.as_vec3().to_array(),
                    part: t.part,
                    outline: t.outline,
                    ..bytemuck::Zeroable::zeroed()
                })
            })
            .collect();
        Arc::new(Self {
            center: DVec3::ZERO,
            radius: 1.,
            fitting_bits: Default::default(),
            spread: 1.,
            selected: OnceLock::new(),
            points,
            bodies: Vec::new(),
            buffer: OnceLock::new(),
            uniform: OnceLock::new(),
        })
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    // Orthographic rays start at the near plane. Test body bounds first,
    // then the actual triangles so openings remain pickable through.
    pub(crate) fn pick(&self, ray: Ray) -> Option<usize> {
        self.pick_pose(ray, glam::DMat4::IDENTITY)
    }
    pub(crate) fn point(&self, p: DVec3) -> DVec3 {
        (p - self.center) / self.radius
    }
    fn model_matrix(&self) -> glam::DMat4 {
        glam::DMat4::from_translation(self.center)
            * glam::DMat4::from_scale(DVec3::splat(self.radius))
    }
    pub(crate) fn normalized(&self, m: glam::DMat4) -> glam::DMat4 {
        let base = self.model_matrix();
        base.inverse() * m * base
    }
    pub(crate) fn moving(&self, index: usize) -> bool {
        self.bodies[index].moving
    }

    // Fit the currently displayed pose, including hardware and all moving children.
    pub(crate) fn posed_bounds(
        &self,
        pose: glam::DMat4,
        selected: Option<usize>,
        selection_only: bool,
    ) -> Option<(DVec3, DVec3)> {
        use benchup_core::assembly::Bounds;
        let bounds = Bounds::from_points(
            self.bodies
                .iter()
                .enumerate()
                .filter(|(i, b)| {
                    (!b.range.is_empty() || !b.board_triangles.is_empty()) && (!selection_only || b.moving || Some(*i) == selected)
                })
                .flat_map(|(_, body)| {
                    Bounds {
                        lo: body.lo,
                        hi: body.hi,
                    }
                    .corners()
                    .map(|p| {
                        let p = self.center + p * self.radius;
                        if body.moving {
                            pose.transform_point3(p)
                        } else {
                            p
                        }
                    })
                }),
        )?;
        Some((bounds.lo, bounds.hi))
    }

    fn pick_pose(&self, ray: Ray, pose: glam::DMat4) -> Option<usize> {
        self.hit_pose(ray, pose).map(|(index, _)| index)
    }
    pub(crate) fn hit_pose(&self, ray: Ray, pose: glam::DMat4) -> Option<(usize, DVec3)> {
        self.hit_visible_pose(ray, pose, false)
    }
    pub(crate) fn hit_visible_pose(
        &self,
        ray: Ray,
        pose: glam::DMat4,
        hide_moving: bool,
    ) -> Option<(usize, DVec3)> {
        self.hit_surface(ray, pose, hide_moving)
            .map(|hit| (hit.body, hit.point))
    }
    pub(crate) fn hit_surface(
        &self,
        ray: Ray,
        pose: glam::DMat4,
        hide_moving: bool,
    ) -> Option<SurfaceHit> {
        self.hit_transformed(ray, pose, hide_moving, 0.)
    }

    pub(crate) fn pick_at(&self, ray: Ray, fraction: f32) -> Option<usize> {
        self.hit_transformed(ray, glam::DMat4::IDENTITY, false, fraction as f64)
            .map(|hit| hit.body)
    }

    fn hit_transformed(
        &self,
        ray: Ray,
        pose: glam::DMat4,
        hide_moving: bool,
        fraction: f64,
    ) -> Option<SurfaceHit> {
        // Invert the CNC explosion or the Assembly motion in the same picking pass.
        let scale = 1. - fraction + fraction / self.spread;
        let inv = pose.inverse();
        let local = Ray {
            origin: inv.transform_point3(ray.origin),
            direction: inv.transform_vector3(ray.direction),
        };
        let mut best = f64::INFINITY;
        let mut hit = None;
        for (i, body) in self.bodies.iter().enumerate() {
            if (body.range.is_empty() && body.board_triangles.is_empty()) || hide_moving && body.moving {
                continue;
            }
            let ray = if body.moving {
                local
            } else if fraction != 0. {
                Ray {
                    origin: (ray.origin - body.offset * (fraction / self.spread)) / scale,
                    direction: ray.direction / scale,
                }
            } else {
                ray
            };
            let mut near = 0_f64;
            let mut far = best;
            for axis in 0..3 {
                let d = ray.direction[axis];
                let min = body.lo[axis] - ray.origin[axis] - 1e-6;
                let max = body.hi[axis] - ray.origin[axis] + 1e-6;
                if d.abs() < 1e-12 {
                    if min > 0. || max < 0. {
                        far = -1.;
                    }
                } else {
                    near = near.max((min / d).min(max / d));
                    far = far.min((min / d).max(max / d));
                }
            }
            if near > far {
                continue;
            }
            let boards = body.board_triangles.iter().map(|t| (*t, None));
            let triangles = self.points[body.range.clone()].chunks_exact(3).enumerate().map(|(i, t)| {
                let hardware = (body.range.start + i * 3)
                    .checked_sub(body.hardware_start)
                    .map(|v| v / BLOCK_VERTICES);
                ([t[0].xyz, t[1].xyz, t[2].xyz], hardware)
            });
            for (t, hardware) in boards.chain(triangles) {
                let p = |j: usize| DVec3::from_array(t[j].map(f64::from));
                let a = p(0);
                let ab = p(1) - a;
                let ac = p(2) - a;
                let h = ray.direction.cross(ac);
                let det = ab.dot(h);
                if det.abs() < 1e-15 {
                    continue;
                }
                let s = ray.origin - a;
                let u = s.dot(h) / det;
                if !(0.0..=1.).contains(&u) {
                    continue;
                }
                let q = s.cross(ab);
                let v = ray.direction.dot(q) / det;
                if v < 0. || u + v > 1. {
                    continue;
                }
                let distance = ac.dot(q) / det;
                if distance >= 0. && distance < best {
                    best = distance;
                    hit = Some((i, hardware));
                }
            }
        }
        hit.map(|(body, hardware)| SurfaceHit {
            body,
            hardware,
            point: self.center + self.radius * (ray.origin + ray.direction * best),
        })
    }

    pub(crate) fn paint(
        self: &Arc<Self>,
        ui: &egui::Ui,
        rect: Rect,
        view: &CameraView,
        selected: Vec<usize>,
        fraction: f32,
        hovered: Option<usize>,
    ) {
        let params = Params {
            matrix: view.matrix().as_mat4().to_cols_array(),
            flags: [
                fraction.to_bits(),
                hovered.map_or(u32::MAX, |i| i as u32),
                ui.visuals().dark_mode as u32,
                0,
            ],
            ..bytemuck::Zeroable::zeroed()
        };
        self.submit(ui, rect, params, selected);
    }

    pub(crate) fn paint_profile(
        self: &Arc<Self>,
        ui: &egui::Ui,
        rect: Rect,
        view: &CameraView,
        active: u32,
    ) {
        let params = Params {
            matrix: view.matrix().as_mat4().to_cols_array(),
            flags: [0, active, 0, PreviewLayer::Profile as u32],
            ..bytemuck::Zeroable::zeroed()
        };
        self.submit(ui, rect, params, Vec::new());
    }

    pub(crate) fn paint_pose(
        self: &Arc<Self>,
        ui: &egui::Ui,
        rect: Rect,
        view: &CameraView,
        selected: usize,
        hovered: Option<usize>,
        pose: glam::DMat4,
        assembly: Option<AssemblyView<'_>>,
    ) {
        let mut params = Params {
            pose: pose.as_mat4().to_cols_array(),
            matrix: view.matrix().as_mat4().to_cols_array(),
            flags: [
                selected as u32,
                hovered.map_or(u32::MAX, |i| i as u32),
                ui.visuals().dark_mode as u32,
                assembly.as_ref().map_or(0, |a| 1 + a.path as u32),
            ],
            ..bytemuck::Zeroable::zeroed()
        };
        if let Some(AssemblyView {
            display,
            hide_moving,
            interact_hover,
            highlighted_fitting,
            camera,
            ..
        }) = assembly
        {
            params.light = crate::app::display_scene::FaceLighting::key_direction(camera)
                .as_vec3()
                .extend(ui.ctx().pixels_per_point())
                .to_array();
            let parallel = camera.projection == Projection::Parallel;
            let eye = if parallel {
                (camera.eye() - camera.target).normalize()
            } else {
                self.point(camera.eye())
            };
            params.eye = eye
                .as_vec3()
                .extend(if parallel { 0. } else { 1. })
                .to_array();
            params.front = crate::theme::FacePalette::for_ui(ui)
                .front
                .to_normalized_gamma_f32();
            use benchup_core::FaceStyle;
            // Only the retained vertices are normalized. The camera, clip
            // planes, guides and picking rays are all in document coordinates.
            params.matrix = (view.matrix() * self.model_matrix())
                .as_mat4()
                .to_cols_array();
            let [r, g, b] = display.background.map(|v| f32::from(v) / 255.);
            let width = if !display.edges {
                0.
            } else if display.profiles {
                display.profile_width as f32
            } else {
                1.
            };
            params.background = [r, g, b, width];
            let fitting = highlighted_fitting
                .and_then(|id| self.fitting_bits.get(&id))
                .copied()
                .unwrap_or(0);
            params.style = [
                fitting | display.grain_direction as u32 | ((display.color_by_tag as u32) << 1),
                display.x_ray as u32,
                match display.face_style {
                    FaceStyle::Materials => 0,
                    FaceStyle::Shaded => 1,
                    FaceStyle::Monochrome => 2,
                    FaceStyle::HiddenLine => 3,
                    FaceStyle::Wireframe => 4,
                },
                // Picking a support panel and hovering with Interact are exclusive.
                // 0 = normal, 1 = hide moving parts, 2+ = interactive body index.
                if hide_moving {
                    1
                } else {
                    interact_hover.map_or(0, |i| i as u32 + 2)
                },
            ];
        }
        self.submit(ui, rect, params, Vec::new());
    }

    /// Each retained mesh has its own uniform, independent of the workspace.
    pub(crate) fn paint_preview(
        self: &Arc<Self>,
        ui: &egui::Ui,
        rect: Rect,
        view: &CameraView,
        highlight: Option<usize>,
        layer: PreviewLayer,
    ) {
        if self.is_empty() {
            return;
        }
        let params = Params {
            pose: glam::Mat4::IDENTITY.to_cols_array(),
            matrix: (layer.projection(view) * self.model_matrix())
                .as_mat4()
                .to_cols_array(),
            flags: [
                u32::MAX,
                highlight.map_or(u32::MAX, |i| i as u32),
                ui.visuals().dark_mode as u32,
                layer as u32,
            ],
            background: [0., 0., 0., ui.ctx().pixels_per_point()],
            style: [0; 4],
            front: crate::theme::FacePalette::for_ui(ui)
                .front
                .to_normalized_gamma_f32(),
            ..bytemuck::Zeroable::zeroed()
        };
        self.submit(ui, rect, params, Vec::new());
    }

    fn submit(self: &Arc<Self>, ui: &egui::Ui, rect: Rect, params: Params, selected: Vec<usize>) {
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(
            rect,
            Draw {
                selected,
                assembly: self.clone(),
                params,
            },
        ));
    }
}

pub(crate) fn camera(angles: Option<[f64; 2]>, size: DVec2) -> Camera {
    let mut camera = Camera {
        projection: Projection::Parallel,
        ..Default::default()
    };
    if let Some([yaw, pitch]) = angles {
        camera.yaw = yaw;
        camera.pitch = pitch;
    }
    camera.distance = 1.06 * (size.y / size.x).max(1.) / (camera.fov * 0.5).tan();
    camera
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Zeroable, bytemuck::Pod)]
struct Params {
    pose: [f32; 16],
    matrix: [f32; 16],
    flags: [u32; 4],
    style: [u32; 4],
    background: [f32; 4],
    light: [f32; 4],
    eye: [f32; 4],
    front: [f32; 4],
}
struct Draw {
    selected: Vec<usize>,
    assembly: Arc<Assembly>,
    params: Params,
}
struct Pipeline {
    opaque: wgpu::RenderPipeline,
    concealed: wgpu::RenderPipeline,
}

pub(super) fn install(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    renderer: &mut egui_wgpu::Renderer,
) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("CNC assembly"),
        source: wgpu::ShaderSource::Wgsl(
            concat!(
                include_str!("surface_appearance.wgsl"),
                "\n",
                include_str!("cnc_view.wgsl")
            )
            .into(),
        ),
    });
    let uniforms = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Assembly camera"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Assembly"),
        bind_group_layouts: &[Some(&uniforms)],
        immediate_size: 0,
    });
    let make_pipeline = |hidden: bool| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(if hidden { "Concealed hardware" } else { "CNC assembly" }),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("project"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Point>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Uint32,2=>Uint32,3=>Unorm8x4,4=>Unorm8x4,5=>Float32x3,6=>Unorm8x4,7=>Float32x3,8=>Float32x3],
            }),Some(wgpu::VertexBufferLayout {
                array_stride:4,
                step_mode:wgpu::VertexStepMode::Vertex,
                attributes:&wgpu::vertex_attr_array![9=>Uint32],
            })],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some(if hidden { "concealed" } else { "shade" }),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: hidden.then_some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(!hidden),
            depth_compare: Some(if hidden { wgpu::CompareFunction::Greater } else { wgpu::CompareFunction::LessEqual }),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
    };
    renderer.callback_resources.insert(Pipeline {
        opaque: make_pipeline(false),
        concealed: make_pipeline(true),
    });
}

impl egui_wgpu::CallbackTrait for Draw {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _: &egui_wgpu::ScreenDescriptor,
        _: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(pipeline) = resources.get::<Pipeline>() {
            self.assembly.buffer.get_or_init(|| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("CNC assembly vertices"),
                    contents: bytemuck::cast_slice(&self.assembly.points),
                    usage: wgpu::BufferUsages::VERTEX,
                })
            });
            let (selection, last) = self.assembly.selected.get_or_init(|| {
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("CNC selection"),
                    size: (self.assembly.points.len() * 4) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                (buffer, Default::default())
            });
            let mut previous = last.lock().unwrap();
            if *previous != self.selected {
                for (parts, value) in [(&*previous, 0u32), (&self.selected, 1u32)] {
                    for &i in parts {
                        let range = &self.assembly.bodies[i].range;
                        if !range.is_empty() {
                            queue.write_buffer(
                                selection,
                                (range.start * 4) as u64,
                                bytemuck::cast_slice(&vec![value; range.len()]),
                            );
                        }
                    }
                }
                previous.clone_from(&self.selected);
            }
            let (camera, _) = self.assembly.uniform.get_or_init(|| {
                let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("CNC camera"),
                    contents: bytemuck::bytes_of(&self.params),
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                });
                let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &pipeline.opaque.get_bind_group_layout(0),
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: buffer.as_entire_binding(),
                    }],
                });
                (buffer, bind)
            });
            queue.write_buffer(camera, 0, bytemuck::bytes_of(&self.params));
        }
        vec![]
    }
    fn paint(
        &self,
        _: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let (Some(pipeline), Some((_, bind)), Some(vertices)) = (
            resources.get::<Pipeline>(),
            self.assembly.uniform.get(),
            self.assembly.buffer.get(),
        ) {
            let range = 0..self.assembly.points.len() as u32;
            pass.set_bind_group(0, bind, &[]);
            pass.set_vertex_buffer(0, vertices.slice(..));
            pass.set_vertex_buffer(1, self.assembly.selected.get().unwrap().0.slice(..));
            // Test the small hardware buffer against the already drawn boards.
            // Do not write depth until the opaque pass, which covers any hidden
            // fragments behind a visible face of the fitting itself.
            if self.params.flags[3] == PreviewLayer::Fitting as u32 {
                pass.set_pipeline(&pipeline.concealed);
                pass.draw(range.clone(), 0..1);
            }
            pass.set_pipeline(&pipeline.opaque);
            pass.draw(range, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_shared_depth_keeps_the_fitting_on_the_correct_side_of_a_board() {
        let size = DVec2::new(360., 260.);
        for yaw in [-0.7, 1.8] {
            let cam = camera(Some([yaw, 0.42]), size);
            let view = cam.view_with_clip_planes(size, cam.distance - 3., cam.distance + 3.);
            let z = |layer: PreviewLayer, point: DVec3| {
                layer.projection(&view).project_point3(point).z as f32
            };
            let board = z(PreviewLayer::Boards, cam.target);
            let toward = (cam.eye() - cam.target).normalize() * 0.001;
            assert!(z(PreviewLayer::Fitting, cam.target + toward) < board);
            assert!(z(PreviewLayer::Fitting, cam.target - toward) > board);
            assert!(z(PreviewLayer::Product, cam.target - toward) < board);
        }
    }

    #[test]
    fn assembly_boards_follow_stock_and_face_paint_during_motion() {
        let mut model =
            crate::project_files::decode(include_bytes!("../../../assets/start/box.bup"))
                .unwrap()
                .model;
        let catalog = Catalog::from_defaults_for_test(&Default::default());
        let parts = [346, 293].map(|id| Geometry {
            faces: model.objects[&id]
                .entities
                .iter()
                .copied()
                .filter(|face| model.faces.contains_key(face))
                .collect(),
            moving: id == 346,
            ..Default::default()
        });
        let colors = |model: &Model| {
            let scene = Assembly::build_with_surfaces(model, &parts, &[], Some(&catalog));
            [0, 1].map(|i| scene.points[scene.bodies[i].range.start].color)
        };
        let [walnut, oak] = colors(&model);
        assert_eq!([walnut[3], oak[3]], [255; 2]);
        assert!(walnut[0] < oak[0]);
        model.face_colors.insert(parts[0].faces[0], [17, 82, 49]);
        assert_eq!(colors(&model), [[17, 82, 49, 255], oak]);
    }
}
