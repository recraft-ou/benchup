//! Retain the vector paths of each projection across frames and sheet edits.
use super::*;
use wgpu::util::DeviceExt;
#[path = "drawing_faces.rs"]
pub(crate) mod faces;

#[derive(Default)]
pub(crate) struct Paths {
    pub segments: Vec<[f32; 6]>,
    gpu: OnceLock<wgpu::Buffer>,
}

struct Pipeline(wgpu::RenderPipeline);
struct Draw {
    paths: Arc<Paths>,
    transform: [f32; 4],
    viewport: [f32; 4],
    highlight: [f32; 4],
    instances: std::ops::Range<u32>,
    bind: OnceLock<wgpu::BindGroup>,
}

impl Paths {
    pub fn paint(
        self: &Arc<Self>,
        painter: &egui::Painter,
        viewport: Rect,
        origin: egui::Pos2,
        scale: f32,
        zoom: f32,
        grid: f32,
    ) {
        self.draw(
            painter,
            viewport,
            origin,
            scale,
            zoom,
            grid,
            0..self.segments.len() as u32,
            [0.; 4],
        );
    }

    /// Only the selected edge's spans are drawn. Its width and dash spacing
    /// are in screen points, independent of the paper or projection scale.
    pub fn highlight(
        self: &Arc<Self>,
        painter: &egui::Painter,
        origin: egui::Pos2,
        scale: f32,
        instances: std::ops::Range<u32>,
        stroke: egui::Stroke,
    ) {
        let [r, g, b, _] = stroke.color.to_normalized_gamma_f32();
        self.draw(
            painter,
            painter.clip_rect(),
            origin,
            scale,
            1.,
            0.,
            instances,
            [r, g, b, stroke.width],
        );
    }

    fn draw(
        self: &Arc<Self>,
        painter: &egui::Painter,
        viewport: Rect,
        origin: egui::Pos2,
        scale: f32,
        zoom: f32,
        grid: f32,
        instances: std::ops::Range<u32>,
        highlight: [f32; 4],
    ) {
        if !viewport.is_positive() || instances.is_empty() || !painter.clip_rect().is_positive() {
            return;
        }
        let offset = origin - viewport.min;
        painter.add(egui_wgpu::Callback::new_paint_callback(
            viewport,
            Draw {
                paths: self.clone(),
                instances,
                highlight,
                viewport: [
                    viewport.width(),
                    viewport.height(),
                    painter.ctx().pixels_per_point(),
                    zoom,
                ],
                transform: [offset.x, offset.y, scale, grid],
                bind: OnceLock::new(),
            },
        ));
    }

    pub fn grid(painter: &egui::Painter, rect: Rect, spacing: f32, zoom: f32) {
        let mut step = spacing;
        if !step.is_finite() || step <= 0. {
            return;
        }
        while step < 5. {
            step *= 2.;
        }
        let mut paths = Self::default();
        paths.segments.push([0.; 6]);
        // Pass the actual cell size separately from the visible stride. Skipping
        // rows at low zoom must not make the remaining dots grow.
        Arc::new(paths).paint(painter, painter.clip_rect(), rect.min, spacing, zoom, step);
    }
}

pub(super) fn install(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    renderer: &mut egui_wgpu::Renderer,
) {
    faces::install(device, format, renderer);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Drawing paths"),
        source: wgpu::ShaderSource::Wgsl(include_str!("drawing_lines.wgsl").into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Drawing paths"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex_main"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: 24,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x2],
            })],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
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
        _: &wgpu::Queue,
        _: &egui_wgpu::ScreenDescriptor,
        _: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(Pipeline(pipeline)) = resources.get::<Pipeline>() {
            self.paths.gpu.get_or_init(|| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Drawing edges"),
                    contents: bytemuck::cast_slice(&self.paths.segments),
                    usage: wgpu::BufferUsages::VERTEX,
                })
            });
            self.bind.get_or_init(|| {
                let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Drawing placement"),
                    contents: bytemuck::cast_slice(&[
                        self.viewport,
                        self.transform,
                        self.highlight,
                    ]),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Drawing placement"),
                    layout: &pipeline.get_bind_group_layout(0),
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform.as_entire_binding(),
                    }],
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
        if let (Some(Pipeline(pipeline)), Some(bind), Some(buffer)) = (
            resources.get::<Pipeline>(),
            self.bind.get(),
            self.paths.gpu.get(),
        ) {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..6, self.instances.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drawings_paths_shader_validates() {
        for shader in [
            include_str!("drawing_lines.wgsl"),
            include_str!("drawing_faces.wgsl"),
        ] {
            let module = wgpu::naga::front::wgsl::parse_str(shader).unwrap();
            wgpu::naga::valid::Validator::new(Default::default(), Default::default())
                .validate(&module)
                .unwrap();
        }
    }
}
