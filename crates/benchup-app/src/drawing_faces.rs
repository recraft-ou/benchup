//! A depth-tested ID buffer for the active drawing view. Hovering another
//! part changes just the selection uniform. No GPU readback or PDF ink.
use super::*;
use std::collections::HashMap;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FaceVertex {
    position: [f32; 3],
    id: u32,
}

pub(crate) struct FaceMesh {
    vertices: Vec<FaceVertex>,
    ids: HashMap<u64, u32>,
    gpu: OnceLock<wgpu::Buffer>,
}

impl FaceMesh {
    pub fn new(
        triangles: impl ExactSizeIterator<Item = (Option<u64>, [DVec3; 3])>,
        far: f64,
        near: f64,
    ) -> Self {
        let mut ids = HashMap::new();
        let mut vertices = Vec::with_capacity(3 * triangles.len());
        let range = (near - far).max(1e-10);
        for (owner, points) in triangles {
            let next = ids.len() as u32 + 1;
            // Unowned geometry still occludes parts but cannot be selected.
            let id = owner.map_or(0, |part| *ids.entry(part).or_insert(next));
            vertices.extend(points.map(|p| FaceVertex {
                position: [p.x as f32, p.y as f32, ((near - p.z) / range * 0.99) as f32],
                id,
            }));
        }
        Self {
            vertices,
            ids,
            gpu: OnceLock::new(),
        }
    }

    pub fn highlight(
        self: &Arc<Self>,
        painter: &egui::Painter,
        origin: egui::Pos2,
        scale: f32,
        owner: u64,
    ) {
        let Some(&id) = self.ids.get(&owner) else {
            return;
        };
        let clip = painter.clip_rect();
        if !clip.is_positive() {
            return;
        }
        let offset = (origin - clip.min) / clip.size();
        let size = (clip.size() * painter.ctx().pixels_per_point()).round();
        painter.add(egui_wgpu::Callback::new_paint_callback(
            clip,
            Highlight {
                mesh: self.clone(),
                transform: [
                    2. * offset.x - 1.,
                    1. - 2. * offset.y,
                    2. * scale / clip.width(),
                    -2. * scale / clip.height(),
                ],
                size: [size.x.max(1.) as u32, size.y.max(1.) as u32],
                id,
                bind: OnceLock::new(),
            },
        ));
    }
}

struct Highlight {
    mesh: Arc<FaceMesh>,
    transform: [f32; 4],
    size: [u32; 2],
    id: u32,
    bind: OnceLock<wgpu::BindGroup>,
}

struct Mask {
    mesh: std::sync::Weak<FaceMesh>,
    transform: [f32; 4],
    size: [u32; 2],
    ids: wgpu::TextureView,
}

struct Pipelines {
    project: wgpu::RenderPipeline,
    overlay: wgpu::RenderPipeline,
    mask: Option<Mask>,
}

pub(super) fn install(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    renderer: &mut egui_wgpu::Renderer,
) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Drawing part selection"),
        source: wgpu::ShaderSource::Wgsl(include_str!("drawing_faces.wgsl").into()),
    });
    let vertex = [Some(wgpu::VertexBufferLayout {
        array_stride: 16,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Uint32],
    })];
    let pipeline = |mask: bool| {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Drawing part selection"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some(if mask { "project_face" } else { "paper_quad" }),
                buffers: if mask { &vertex } else { &[] },
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(if mask { "face_id" } else { "highlight" }),
                targets: &[Some(wgpu::ColorTargetState {
                    format: if mask {
                        wgpu::TextureFormat::R32Uint
                    } else {
                        format
                    },
                    blend: (!mask).then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(mask),
                depth_compare: Some(if mask {
                    wgpu::CompareFunction::Less
                } else {
                    wgpu::CompareFunction::Always
                }),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        })
    };
    renderer.callback_resources.insert(Pipelines {
        project: pipeline(true),
        overlay: pipeline(false),
        mask: None,
    });
}

impl Highlight {
    fn render_mask(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
    ) -> Mask {
        let vertices = self.mesh.gpu.get_or_init(|| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Drawing faces"),
                contents: bytemuck::cast_slice(&self.mesh.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            })
        });
        let texture = |format, usage| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("Drawing part selection"),
                    size: wgpu::Extent3d {
                        width: self.size[0],
                        height: self.size[1],
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let ids = texture(
            wgpu::TextureFormat::R32Uint,
            usage | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let depth = texture(wgpu::TextureFormat::Depth32Float, usage);
        let transform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Drawing face transform"),
            contents: bytemuck::cast_slice(&self.transform),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: transform.as_entire_binding(),
            }],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Drawing visible face IDs"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &ids,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.draw(0..self.mesh.vertices.len() as u32, 0..1);
        Mask {
            mesh: Arc::downgrade(&self.mesh),
            transform: self.transform,
            size: self.size,
            ids,
        }
    }
}

impl egui_wgpu::CallbackTrait for Highlight {
    fn prepare(
        &self,
        device: &wgpu::Device,
        _: &wgpu::Queue,
        _: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(pipelines) = resources.get_mut::<Pipelines>() {
            // One active selection, bounded by the visible portion of the view
            // even at maximum zoom. Do not pin old sheets in renderer resources.
            if pipelines.mask.as_ref().is_none_or(|mask| {
                mask.mesh.as_ptr() != Arc::as_ptr(&self.mesh)
                    || mask.transform != self.transform
                    || mask.size != self.size
            }) {
                pipelines.mask = Some(self.render_mask(device, encoder, &pipelines.project));
            }
            let mask = pipelines.mask.as_ref().unwrap();
            self.bind.get_or_init(|| {
                let id = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Selected drawing face"),
                    contents: bytemuck::cast_slice(&[self.id, 0, 0, 0]),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &pipelines.overlay.get_bind_group_layout(0),
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&mask.ids),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: id.as_entire_binding(),
                        },
                    ],
                })
            });
        }
        vec![]
    }

    fn paint(
        &self,
        _: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let (Some(pipelines), Some(bind)) = (resources.get::<Pipelines>(), self.bind.get()) {
            pass.set_pipeline(&pipelines.overlay);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawings_part_mask_groups_faces_by_instance_and_keeps_occluders() {
        let triangles = [Some(31), Some(42), Some(31), None]
            .into_iter()
            .map(|owner| (owner, [DVec3::ZERO, DVec3::X, DVec3::Y]));
        let mesh = FaceMesh::new(triangles, -1., 1.);
        let selected = mesh.ids[&31];
        assert_ne!(selected, 0);
        assert_ne!(selected, mesh.ids[&42]);
        for (face, id) in mesh.vertices.chunks_exact(3).zip([selected, mesh.ids[&42], selected, 0]) {
            assert!(face.iter().all(|v| v.id == id));
        }
    }
}
