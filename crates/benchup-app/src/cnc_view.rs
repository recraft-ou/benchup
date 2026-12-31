//! Small orthographic assembly view. Only camera and selection change while
//! orbiting. Both the depth pass and pointer rays use the same centered mesh.
use super::*;
use benchup_core::{Projection, Ray};
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Point {
    xyz: [f32; 3],
    part: u32,
    outline: u32,
    exploded: [f32; 3],
}

struct Body {
    range: std::ops::Range<usize>,
    lo: DVec3,
    hi: DVec3,
    offset: DVec3,
}

pub(crate) struct ProfileTriangle {
    pub vertices: [DVec3; 3],
    pub part: u32,
    // Three bits for visible edges, three for highlighted cut edges.
    pub outline: u32,
}

pub(crate) struct Assembly {
    profile: bool,
    points: Vec<Point>,
    bodies: Vec<Body>,
    spread: f64,
    buffer: OnceLock<wgpu::Buffer>,
    selected: OnceLock<(wgpu::Buffer, std::sync::Mutex<Vec<usize>>)>,
    uniform: OnceLock<(wgpu::Buffer, wgpu::BindGroup)>,
}

impl Assembly {
    pub(crate) fn new(model: &Model, parts: &[crate::cutting_plan::cnc::Part]) -> Arc<Self> {
        let mut points = Vec::new();
        let mut bodies = Vec::new();
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = -lo;
        for part in parts {
            for id in &part.evaluated_faces {
                let face = &model.faces[id];
                for id in &face.vertices {
                    if let Some(v) = model.vertices.get(id) {
                        lo = lo.min(v.position);
                        hi = hi.max(v.position);
                    }
                }
            }
            bodies.push(Body {
                offset: DVec3::ZERO,
                range: 0..0,
                lo: DVec3::splat(f64::INFINITY),
                hi: DVec3::splat(f64::NEG_INFINITY),
            });
        }
        let center = (lo + hi) * 0.5;
        let radius = (hi - center).length().max(1e-9);
        for (i, (part, body)) in parts.iter().zip(&mut bodies).enumerate() {
            body.range.start = points.len();
            for id in &part.evaluated_faces {
                let triangles = model.face_triangles(&model.faces[id]);
                // Only edges used once belong to a face boundary. Keep the
                // triangulation diagonals out of the shaded preview.
                let edge = |t: &[DVec3; 3], j: usize| {
                    let a = t[(j + 1) % 3].to_array().map(f64::to_bits);
                    let b = t[(j + 2) % 3].to_array().map(f64::to_bits);
                    (a.min(b), a.max(b))
                };
                let mut boundary = std::collections::HashSet::new();
                for t in &triangles {
                    for j in 0..3 {
                        let key = edge(t, j);
                        if !boundary.insert(key) {
                            boundary.remove(&key);
                        }
                    }
                }
                for t in triangles {
                    let outline = (0..3).fold(0, |bits, j| {
                        bits | ((boundary.contains(&edge(&t, j)) as u32) << j)
                    });
                    for p in t {
                        let p = (p - center) / radius;
                        body.lo = body.lo.min(p);
                        body.hi = body.hi.max(p);
                        points.push(Point {
                            xyz: p.as_vec3().to_array(),
                            part: i as u32,
                            outline,
                            exploded: [0.; 3],
                        });
                    }
                }
            }
            body.range.end = points.len();
        }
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
        for body in &bodies {
            for point in &mut points[body.range.clone()] {
                let p = DVec3::from_array(point.xyz.map(f64::from));
                point.exploded = ((p + body.offset) / spread).as_vec3().to_array();
            }
        }
        Arc::new(Self {
            spread,
            selected: OnceLock::new(),
            profile: false,
            points,
            bodies,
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
                    exploded: p.as_vec3().to_array(),
                    part: t.part,
                    outline: t.outline,
                })
            })
            .collect();
        Arc::new(Self {
            profile: true,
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
    #[cfg(test)]
    pub(crate) fn pick(&self, ray: Ray) -> Option<usize> {
        self.pick_at(ray, 0.)
    }

    pub(crate) fn pick_at(&self, ray: Ray, fraction: f32) -> Option<usize> {
        // Invert the shader interpolation for the ray. Scale is common to
        // all bodies, so depth comparisons are still in one coordinate frame.
        let fraction = f64::from(fraction);
        let scale = 1. - fraction + fraction / self.spread;
        let mut best = f64::INFINITY;
        let mut hit = None;
        for (i, body) in self.bodies.iter().enumerate() {
            if body.range.is_empty() {
                continue;
            }
            let ray = Ray {
                origin: (ray.origin - body.offset * (fraction / self.spread)) / scale,
                ..ray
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
            for t in self.points[body.range.clone()].chunks_exact(3) {
                let p = |j: usize| DVec3::from_array(t[j].xyz.map(f64::from));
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
                    hit = Some(i);
                }
            }
        }
        hit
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
                self.profile as u32,
            ],
        };
        ui.painter().add(egui_wgpu::Callback::new_paint_callback(
            rect,
            Draw {
                assembly: self.clone(),
                selected,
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
    matrix: [f32; 16],
    flags: [u32; 4],
}
struct Draw {
    selected: Vec<usize>,
    assembly: Arc<Assembly>,
    params: Params,
}
struct Pipeline(wgpu::RenderPipeline);

pub(super) fn install(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    renderer: &mut egui_wgpu::Renderer,
) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("CNC assembly"),
        source: wgpu::ShaderSource::Wgsl(include_str!("cnc_view.wgsl").into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("CNC assembly"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("project"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Point>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Uint32,2=>Uint32,3=>Float32x3],
            }),Some(wgpu::VertexBufferLayout{
                array_stride:4,
                step_mode:wgpu::VertexStepMode::Vertex,
                attributes:&wgpu::vertex_attr_array![4=>Uint32],
            })],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("shade"),
            targets: &[Some(format.into())],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    renderer.callback_resources.insert(Pipeline(pipeline));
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
        if let Some(Pipeline(pipeline)) = resources.get::<Pipeline>() {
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
                    layout: &pipeline.get_bind_group_layout(0),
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
        if let (Some(Pipeline(pipeline)), Some((_, bind)), Some(vertices)) = (
            resources.get::<Pipeline>(),
            self.assembly.uniform.get(),
            self.assembly.buffer.get(),
        ) {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.set_vertex_buffer(0, vertices.slice(..));
            pass.set_vertex_buffer(1, self.assembly.selected.get().unwrap().0.slice(..));
            pass.draw(0..self.assembly.points.len() as u32, 0..1);
        }
    }
}
