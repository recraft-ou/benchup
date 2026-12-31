//! Instanced soft ground shadows for visible connected parts.
use super::{EntityCache, Explosion, ScaleTransform};
use benchup_core::{Camera, DVec2, DVec3, DisplaySettings, Model, Projection};
use eframe::{egui, egui_wgpu, wgpu};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    ops::Range,
    sync::{Arc, OnceLock},
};
use wgpu::util::DeviceExt;

const LEVEL_TOLERANCE: f64 = 1e-9;

#[derive(Default)]
pub(crate) struct Cache {
    footprint: Option<Arc<Footprint>>,
    panes: BTreeMap<[u32; 4], Pane>,
}

struct Footprint {
    revision: u64,
    selection: Option<BTreeSet<u64>>,
    origin: DVec3,
    // Lowest visible point of the stationary and scaling parts, respectively.
    bottom: [f64; 2],
    offsets: Option<Arc<BTreeMap<u64, DVec3>>>,
    // Each owner's lowest visible point and vertical travel, including loose geometry.
    floor_motion: Vec<(f64, f64)>,
    parts: Vec<Part>,
    group_ranges: HashMap<u64, Range<u32>>,
    buffer: OnceLock<wgpu::Buffer>,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Part {
    center_and_scale: [f32; 4],
    axes: [f32; 4],
    inner: [f32; 2],
    offset: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniform {
    matrix: [[f32; 4]; 4],
    pivot_and_floor: [f32; 4],
    scale_and_opacity: [f32; 4],
    section_and_explosion: [f32; 4],
}

struct Gpu {
    buffer: wgpu::Buffer,
    bind: wgpu::BindGroup,
    mask: wgpu::TextureView,
    mask_bind: wgpu::BindGroup,
}

struct Pane {
    last_frame: u64,
    gpu: Arc<OnceLock<Gpu>>,
    size: [u32; 2],
    uniform: Uniform,
    footprint: std::sync::Weak<Footprint>,
    instances: Range<u32>,
    prepared: Arc<OnceLock<()>>,
}

struct Pipeline {
    coverage: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
}
struct Callback {
    size: [u32; 2],
    prepared: Arc<OnceLock<()>>,
    uniform: Uniform,
    gpu: Arc<OnceLock<Gpu>>,
    footprint: Arc<Footprint>,
    instances: Range<u32>,
}

fn root(links: &mut [usize], mut face: usize) -> usize {
    while links[face] != face {
        links[face] = links[links[face]];
        face = links[face];
    }
    face
}

fn fit_part(points: &[DVec3], scaling: bool) -> Option<Part> {
    let count = points.len() as f64;
    let mean = points.iter().map(|p| p.truncate()).sum::<DVec2>() / count;
    let spread = points.iter().fold(DVec3::ZERO, |acc, point| {
        let p = point.truncate() - mean;
        acc + DVec3::new(p.x * p.x - p.y * p.y, 2. * p.x * p.y, p.length_squared())
    });
    // Align the footprint with the part's long direction, even on a diagonal.
    let angle = if spread.truncate().length() > spread.z * 0.01 {
        spread.y.atan2(spread.x) * 0.5
    } else {
        0.
    };
    let bounds = |axis: DVec2| {
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = -lo;
        for point in points {
            let xy = point.truncate();
            let p = DVec3::new(xy.dot(axis), xy.dot(axis.perp()), point.z);
            lo = lo.min(p);
            hi = hi.max(p);
        }
        (lo, hi)
    };
    let mut x = DVec2::from_angle(angle);
    let (mut lo, mut hi) = bounds(x);
    // Joinery can add asymmetric vertices above a square foot and skew its
    // principal axes. At the lowest level, the clockwise-most ray from the
    // leftmost corner is a boundary edge, even for a subdivided base.
    let base = points
        .iter()
        .filter(|p| p.z <= lo.z + LEVEL_TOLERANCE)
        .map(|p| p.truncate());
    if let Some(corner) = base
        .clone()
        .min_by(|a, b| a.x.total_cmp(&b.x).then_with(|| a.y.total_cmp(&b.y)))
    {
        let edge = base
            .map(|p| p - corner)
            .filter(|v| v.length_squared() > 1e-18)
            .reduce(|a, b| if a.perp_dot(b) < 0. { b } else { a });
        if let Some(axis) = edge.map(|v| v.normalize()) {
            let (base_lo, base_hi) = bounds(axis);
            let base_size = base_hi - base_lo;
            let size = hi - lo;
            if base_size.x * base_size.y < size.x * size.y * (1. - 1e-10) {
                x = axis;
                lo = base_lo;
                hi = base_hi;
            }
        }
    }
    let y = x.perp();
    let half_size = (hi - lo).truncate() * 0.5;
    if half_size.min_element() <= 1e-9 {
        return None;
    }
    let middle = lo.truncate() + half_size;
    let center = x * middle.x + y * middle.y;
    // Let a narrow board's contact shadow reach beyond its visible edges.
    let long_side = half_size.max_element();
    let feather = (half_size.min_element() * 0.55).clamp(long_side * 0.035, long_side * 0.18);
    let outer = half_size + feather;
    let inner = (half_size - feather).max(DVec2::ZERO) / outer;
    let a = x * outer.x;
    let b = y * outer.y;
    Some(Part {
        center_and_scale: [
            center.x as f32,
            center.y as f32,
            lo.z as f32,
            u8::from(scaling) as f32,
        ],
        axes: [a.x as f32, a.y as f32, b.x as f32, b.y as f32],
        inner: inner.as_vec2().to_array(),
        offset: [0.; 3],
    })
}

impl Footprint {
    fn new(
        model: &Model,
        entities: &EntityCache,
        revision: u64,
        selection: Option<&BTreeSet<u64>>,
        offsets: Option<&Arc<BTreeMap<u64, DVec3>>>,
    ) -> Self {
        let scaled_faces = selection.map(|ids| model.expand_entities(ids));
        let mut links = Vec::new();
        let mut owners = HashMap::new();
        let mut faces = Vec::new();
        for face in model
            .faces
            .values()
            .filter(|face| !entities.get(face.id).hidden)
        {
            let index = links.len();
            let parent = entities.parent(face.id);
            let scaled = scaled_faces
                .as_ref()
                .is_some_and(|ids| ids.contains(&face.id));
            links.push(index);
            faces.push((face, scaled));
            // Ownership keeps touching objects separate. Shared vertices also
            // identify individual pieces made from loose, ungrouped faces.
            for &vertex in face.vertices.iter().chain(face.holes.iter().flatten()) {
                if let Some(&adjacent) = owners.get(&(parent, scaled, vertex)) {
                    let current = root(&mut links, index);
                    let other = root(&mut links, adjacent);
                    links[current.max(other)] = current.min(other);
                } else {
                    owners.insert((parent, scaled, vertex), index);
                }
            }
        }
        let origin = model
            .vertices
            .values()
            .next()
            .map_or(DVec3::ZERO, |v| v.position);
        let mut groups = BTreeMap::<usize, Vec<DVec3>>::new();
        let mut bottom = [f64::INFINITY; 2];
        let mut owner_bottom = HashMap::new();
        for ((owner, scaled, vertex), face) in owners {
            let point = model.vertices[&vertex].position - origin;
            let index = usize::from(scaled);
            bottom[index] = bottom[index].min(point.z);
            if offsets.is_some() {
                let z = owner_bottom.entry(owner).or_insert(point.z);
                *z = z.min(point.z);
            }
            groups
                .entry(root(&mut links, face))
                .or_default()
                .push(point);
        }
        // Sort by the full ownership path so each group and its descendants
        // occupy one contiguous slice of the retained instance buffer.
        let mut by_path = BTreeMap::<Vec<u64>, Vec<Part>>::new();
        let mut add_part = |id, points: &[DVec3], scaled| {
            if let Some(part) = fit_part(points, scaled) {
                let mut path = Vec::new();
                let mut parent = entities.parent(id);
                while let Some(object) = parent {
                    path.push(object);
                    parent = entities.parent(object);
                }
                path.reverse();
                by_path.entry(path).or_default().push(part);
            }
        };
        let mut flat_groups = BTreeSet::new();
        for (index, points) in groups {
            if points
                .iter()
                .all(|p| (p.z - points[0].z).abs() <= LEVEL_TOLERANCE)
            {
                flat_groups.insert(index);
            } else {
                add_part(faces[index].0.id, &points, faces[index].1);
            }
        }
        if !flat_groups.is_empty() {
            // Touching sketch faces can form an L. Fitting their shared bounds
            // would cast a shadow over the empty corner.
            let mut points = Vec::new();
            for (index, (face, scaled)) in faces.into_iter().enumerate() {
                if flat_groups.contains(&root(&mut links, index)) {
                    points.clear();
                    points.extend(
                        face.vertices
                            .iter()
                            .map(|id| model.vertices[id].position - origin),
                    );
                    add_part(face.id, &points, scaled);
                }
            }
        }

        let offset = |owner: Option<u64>| {
            owner
                .and_then(|id| offsets?.get(&id))
                .copied()
                .unwrap_or_default()
        };
        let floor_motion = owner_bottom
            .into_iter()
            .map(|(owner, z)| (z, offset(owner).z))
            .collect();
        let mut parts = Vec::new();
        let mut group_ranges = HashMap::new();
        for (path, mut batch) in by_path {
            // The resident renderer translates each face by its immediate owner.
            if offsets.is_some() {
                let delta = offset(path.last().copied()).as_vec3().to_array();
                for part in &mut batch {
                    part.offset = delta;
                }
            }
            let start = parts.len() as u32;
            parts.extend(batch);
            let end = parts.len() as u32;
            for group in path {
                group_ranges.entry(group).or_insert(start..end).end = end;
            }
        }
        Self {
            revision,
            selection: selection.cloned(),
            origin,
            bottom,
            offsets: offsets.cloned(),
            floor_motion,
            parts,
            group_ranges,
            buffer: OnceLock::new(),
        }
    }
}

impl Cache {
    pub(crate) fn paint(
        &mut self,
        painter: &egui::Painter,
        rect: egui::Rect,
        camera: &Camera,
        model: &Model,
        entities: &EntityCache,
        revision: u64,
        scale_preview: Option<(ScaleTransform, &BTreeSet<u64>)>,
        explosion: Option<&Explosion>,
        display: &DisplaySettings,
        dark: bool,
    ) {
        let inclination = camera.pitch.sin();
        if inclination <= 0.02 {
            return;
        }
        // Scaling and explosion progress only change the uniform. At full
        // separation the cached offsets stay valid with a zero multiplier.
        let selection = scale_preview.map(|(_, selection)| selection);
        let offsets = explosion.map(|(offsets, _)| offsets);
        let amount = explosion.map_or(0., |(_, amount)| *amount);
        if self.footprint.as_ref().is_none_or(|footprint| {
            footprint.revision != revision
                || footprint.selection.as_ref() != selection
                || offsets.is_some_and(|map| {
                    footprint
                        .offsets
                        .as_ref()
                        .is_none_or(|old| !Arc::ptr_eq(old, map))
                })
        }) {
            self.footprint = Some(Arc::new(Footprint::new(
                model, entities, revision, selection, offsets,
            )));
        }
        let footprint = self.footprint.as_ref().unwrap();
        // Wireframe neighbors still set the floor, even when only the active
        // group casts a shadow. Changing scope only invalidates the pane mask.
        let instances = match crate::app::display_scene::emphasized_group(display, model) {
            Some(group) => footprint
                .group_ranges
                .get(&group)
                .cloned()
                .unwrap_or_default(),
            None => 0..footprint.parts.len() as u32,
        };
        if instances.is_empty() {
            return;
        }
        let (pivot, factors) = scale_preview.map_or((DVec3::ZERO, DVec3::ONE), |(scale, _)| {
            (scale.pivot - footprint.origin, scale.factors)
        });
        let [stationary, moving] = footprint.bottom;
        let floor = if amount != 0. {
            // The lowest owner can change during the transition.
            footprint
                .floor_motion
                .iter()
                .map(|(z, dz)| z + dz * f64::from(amount))
                .fold(f64::INFINITY, f64::min)
        } else {
            stationary.min(pivot.z + (moving - pivot.z) * factors.z)
        };
        if camera.projection == Projection::Perspective
            && camera.eye().z <= floor + footprint.origin.z
        {
            return;
        }
        let mut camera = camera.clone();
        camera.target -= footprint.origin;
        let size = DVec2::new(rect.width() as f64, rect.height() as f64);
        let opacity = if dark { 0.70 } else { 0.28 };
        let fade = ((inclination - 0.02) / 0.12).clamp(0., 1.);
        let limits = display.section_limits().map(|limit| limit.unwrap_or(1e20));
        let uniform = Uniform {
            matrix: camera.matrix(size).as_mat4().to_cols_array_2d(),
            pivot_and_floor: pivot.as_vec3().extend(floor as f32).to_array(),
            scale_and_opacity: factors.as_vec3().extend((opacity * fade) as f32).to_array(),
            section_and_explosion: (DVec3::from_array(limits) - footprint.origin)
                .as_vec3()
                .extend(amount)
                .to_array(),
        };

        // Callback preparation runs before any pane is painted. Each camera
        // gets its own uniform buffer and shares the retained instance buffer.
        let frame = painter.ctx().cumulative_frame_nr();
        self.panes
            .retain(|_, pane| frame.saturating_sub(pane.last_frame) <= 1);
        let key = [rect.min.x, rect.min.y, rect.max.x, rect.max.y].map(f32::to_bits);
        let ppp = painter.pixels_per_point();
        let size = [rect.x_range(), rect.y_range()]
            .map(|range| ((range.max * ppp).round() - (range.min * ppp).round()).max(1.) as u32);
        let pane = self.panes.entry(key).or_insert_with(|| Pane {
            last_frame: frame,
            gpu: Default::default(),
            size,
            uniform,
            footprint: Arc::downgrade(footprint),
            instances: instances.clone(),
            prepared: Default::default(),
        });
        pane.last_frame = frame;
        let source = Arc::downgrade(footprint);
        if pane.size != size
            || pane.uniform != uniform
            || pane.instances != instances
            || !pane.footprint.ptr_eq(&source)
        {
            if pane.size != size {
                pane.gpu = Default::default();
            }
            pane.size = size;
            pane.uniform = uniform;
            pane.footprint = source;
            pane.instances = instances.clone();
            pane.prepared = Default::default();
        }
        painter.add(egui_wgpu::Callback::new_paint_callback(
            rect,
            Callback {
                uniform,
                size,
                prepared: pane.prepared.clone(),
                gpu: pane.gpu.clone(),
                footprint: Arc::clone(footprint),
                instances,
            },
        ));
    }
}

pub(super) fn install(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    renderer: &mut egui_wgpu::Renderer,
) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Ground shadow"),
        source: wgpu::ShaderSource::Wgsl(include_str!("ground_shadow.wgsl").into()),
    });
    let strongest = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Max,
    };
    let coverage = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Ground shadow"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex_main"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Part>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x2, 3 => Float32x3],
            })],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::R8Unorm,
                blend: Some(wgpu::BlendState { color: strongest, alpha: strongest }),
                write_mask: wgpu::ColorWrites::RED,
            })],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let composite = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Apply ground shadow"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("composite_vertex"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("composite_fragment"),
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
    renderer.callback_resources.insert(Pipeline {
        coverage,
        composite,
    });
}

impl egui_wgpu::CallbackTrait for Callback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if let Some(pipeline) = resources.get::<Pipeline>() {
            if self.prepared.get().is_some() {
                return vec![];
            }
            let parts = self.footprint.buffer.get_or_init(|| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Ground shadow parts"),
                    contents: bytemuck::cast_slice(&self.footprint.parts),
                    usage: wgpu::BufferUsages::VERTEX,
                })
            });
            let gpu = self.gpu.get_or_init(|| {
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Ground shadow parameters"),
                    size: std::mem::size_of::<Uniform>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Ground shadow parameters"),
                    layout: &pipeline.coverage.get_bind_group_layout(0),
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: buffer.as_entire_binding(),
                    }],
                });
                let mask = device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some("Ground shadow coverage"),
                        size: wgpu::Extent3d {
                            width: self.size[0],
                            height: self.size[1],
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::R8Unorm,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                            | wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    })
                    .create_view(&Default::default());
                let mask_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Ground shadow coverage"),
                    layout: &pipeline.composite.get_bind_group_layout(0),
                    entries: &[wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&mask),
                    }],
                });
                Gpu {
                    buffer,
                    bind,
                    mask,
                    mask_bind,
                }
            });
            queue.write_buffer(&gpu.buffer, 0, bytemuck::bytes_of(&self.uniform));
            // Blend footprints by maximum coverage before darkening the backdrop once.
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Ground shadow coverage"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &gpu.mask,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&pipeline.coverage);
            pass.set_bind_group(0, &gpu.bind, &[]);
            // Offset the buffer instead of using a nonzero first instance on WebGL.
            let offset = u64::from(self.instances.start) * std::mem::size_of::<Part>() as u64;
            pass.set_vertex_buffer(0, parts.slice(offset..));
            pass.draw(0..6, 0..self.instances.len() as u32);
            self.prepared.get_or_init(|| ());
        }
        vec![]
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &egui_wgpu::CallbackResources,
    ) {
        if let (Some(pipeline), Some(gpu)) = (resources.get::<Pipeline>(), self.gpu.get()) {
            pass.set_pipeline(&pipeline.composite);
            pass.set_bind_group(0, &gpu.mask_bind, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt;

    fn rectangle(model: &mut Model, corners: [DVec3; 4]) -> u64 {
        let [a, b, c, d] = corners;
        model.draw_polyline(&[a, b, c, d, a], true).unwrap();
        *model.faces.keys().next_back().unwrap()
    }

    fn board(model: &mut Model, center: DVec2, angle: f64) -> u64 {
        let axis = DVec2::from_angle(angle);
        let corners = [(-1., -0.1), (1., -0.1), (1., 0.1), (-1., 0.1)]
            .map(|(x, y)| (center + axis * x + axis.perp() * y).extend(0.));
        rectangle(model, corners)
    }

    fn paint_frame(
        ctx: &egui::Context,
        cache: &mut Cache,
        model: &Model,
        entities: &EntityCache,
        group_emphasis: bool,
        explosion: Option<&Explosion>,
    ) {
        let display = DisplaySettings {
            group_emphasis,
            ..Default::default()
        };
        let _ = ctx.run_test_ui(Default::default(), |ui| {
            cache.paint(
                ui.painter(),
                ui.max_rect(),
                &Camera::default(),
                model,
                entities,
                1,
                None,
                explosion,
                &display,
                false,
            );
        });
    }

    #[test]
    fn exploded_shadows_follow_nested_parts_and_reverse_without_rebuilding() {
        let mut model = Model::default();
        board(&mut model, DVec2::ZERO, 0.);
        let child = model
            .make_object(&model.selectable_entities(), false, "Child")
            .unwrap();
        let parent = model
            .make_object(&BTreeSet::from([child]), false, "Parent")
            .unwrap();
        let child = *model.objects[&parent].entities.first().unwrap();
        model
            .move_selection(&BTreeSet::from([parent]), -DVec3::Z)
            .unwrap();
        board(&mut model, DVec2::Y * 4., 0.);
        let offsets = Arc::new(BTreeMap::from([
            (parent, DVec3::X),
            (child, DVec3::new(0., -4., -2.)),
        ]));
        let ctx = egui::Context::default();
        let mut entities = EntityCache::default();
        entities.update(&model);
        let mut cache = Cache::default();
        // A restored exploded view starts at rest, before any offsets are supplied.
        paint_frame(&ctx, &mut cache, &model, &entities, false, None);
        let mut previous = None;
        for amount in [-0.25, -0.75, -1., -0.5, 0., -0.25] {
            let motion = (amount != 0.).then(|| (offsets.clone(), amount));
            paint_frame(&ctx, &mut cache, &model, &entities, false, motion.as_ref());
            let footprint = cache.footprint.as_ref().unwrap();
            let pane = cache.panes.values().next().unwrap();
            let uniform = pane.uniform;
            assert_eq!(uniform.section_and_explosion[3], amount);
            let floor = footprint.origin.z + f64::from(uniform.pivot_and_floor[3]);
            assert!((floor - (-1. - 2. * f64::from(amount)).min(0.)).abs() < 1e-6);
            let moving = footprint.group_ranges[&child].start as usize;
            assert_eq!(footprint.parts[moving].offset, [0., -4., -2.]);
            assert_eq!(footprint.parts[0].offset, [0.; 3]);
            if let Some((old, mask)) = previous {
                assert!(Arc::ptr_eq(&old, footprint));
                assert!(!Arc::ptr_eq(&mask, &pane.prepared));
            }
            previous = Some((footprint.clone(), pane.prepared.clone()));
        }
    }

    #[test]
    fn group_edits_change_only_the_shadow_mask_and_keep_the_scene_floor() {
        let mut model = Model::default();
        board(&mut model, DVec2::ZERO, 0.);
        model
            .make_object(&model.selectable_entities(), false, "Child")
            .unwrap();
        board(&mut model, DVec2::Y * 3., 0.);
        let outer = model
            .make_object(&model.selectable_entities(), false, "Outer")
            .unwrap();
        let child = *model.objects[&outer]
            .entities
            .iter()
            .find(|id| model.objects.contains_key(id))
            .unwrap();
        model
            .move_selection(&BTreeSet::from([outer]), DVec3::Z)
            .unwrap();
        board(&mut model, DVec2::Y * 6., 0.);

        let mut cache = Cache::default();
        let mut entities = EntityCache::default();
        let ctx = egui::Context::default();
        let mut paint = |context, group_emphasis| {
            model.edit_context = context;
            entities.update_for_revision(&model, 1);
            paint_frame(&ctx, &mut cache, &model, &entities, group_emphasis, None);
            let footprint = cache.footprint.as_ref().unwrap();
            let pane = cache.panes.values().next().unwrap();
            let floor = footprint.origin.z + f64::from(pane.uniform.pivot_and_floor[3]);
            assert!(floor.abs() < 1e-6);
            let mut centers: Vec<_> = pane
                .instances
                .clone()
                .map(|i| {
                    let part = footprint.parts[i as usize];
                    (footprint.origin.y + f64::from(part.center_and_scale[1])).round() as i32
                })
                .collect();
            centers.sort();
            (centers, footprint.clone(), pane.prepared.clone())
        };
        let (all, original, full_mask) = paint(None, true);
        assert_eq!(all, [0, 3, 6]);
        let (parent, _, parent_mask) = paint(Some(outer), true);
        assert_eq!(parent, [0, 3]);
        assert!(!Arc::ptr_eq(&full_mask, &parent_mask));
        let (nested, _, nested_mask) = paint(Some(child), true);
        assert_eq!(nested, [0]);
        assert!(!Arc::ptr_eq(&parent_mask, &nested_mask));
        assert!(Arc::ptr_eq(&nested_mask, &paint(Some(child), true).2));
        assert_eq!(paint(Some(child), false).0, all);
        assert_eq!(paint(Some(child), true).0, nested);
        let (restored, retained, _) = paint(None, true);
        assert_eq!(restored, all);
        assert!(Arc::ptr_eq(&original, &retained));
    }

    #[test]
    fn touching_sketch_rectangles_leave_the_empty_corner_unshaded() {
        for angle in [0., 0.37] {
            let axis = DVec2::from_angle(angle);
            let point = |(x, y): (f64, f64)| (axis * x + axis.perp() * y).extend(0.);
            let mut model = Model::default();
            let first = rectangle(
                &mut model,
                [(0., 0.), (4., 0.), (4., 0.2), (0., 0.2)].map(point),
            );
            let second = rectangle(
                &mut model,
                [(0., 0.2), (0.2, 0.2), (0.2, 4.), (0., 4.)].map(point),
            );
            assert_eq!(model.faces.len(), 2);
            assert!(
                model.faces[&first]
                    .vertices
                    .iter()
                    .any(|id| model.faces[&second].vertices.contains(id))
            );

            let mut entities = EntityCache::default();
            entities.update(&model);
            let shadow = Footprint::new(&model, &entities, 0, None, None);
            assert_eq!(shadow.parts.len(), 2);
            for part in shadow.parts {
                let [ax, ay, bx, by] = part.axes;
                let narrow_extent = ax.hypot(ay).min(bx.hypot(by));
                assert!(narrow_extent < 0.18, "{narrow_extent}");
            }
        }
    }

    #[test]
    fn machining_above_a_square_foot_keeps_its_shadow_aligned_with_the_base() {
        for angle in [0., 0.32_f64, -0.8] {
            let axis = DVec2::from_angle(angle);
            let position = |x: f64, y: f64, z: f64| (axis * x + axis.perp() * y).extend(z);
            let mut points = Vec::new();
            for z in [0., 1.] {
                for (x, y) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
                    points.push(position(x, y, z));
                }
            }
            points.extend([position(0.8, 0.6, 0.8), position(0.7, 0.6, 0.9)]);
            let part = fit_part(&points, false).unwrap();
            let x = DVec2::new(part.axes[0].into(), part.axes[1].into());
            let alignment = x.normalize().dot(axis).abs();
            assert!(alignment < 1e-6 || alignment > 1. - 1e-6);
            assert!((x.length() - 1.18).abs() < 1e-6);
        }
    }

    #[test]
    fn separated_boards_keep_their_own_shadow_footprints() {
        let mut model = Model::default();
        let first = board(&mut model, DVec2::ZERO, 0.);
        let angle = std::f64::consts::FRAC_PI_4;
        board(&mut model, DVec2::new(0., 3.), angle);
        model.push_pull(first, 0.04).unwrap();
        let mut entities = EntityCache::default();
        entities.update(&model);
        let footprint = Footprint::new(&model, &entities, 0, None, None);
        assert_eq!(footprint.parts.len(), 2);
        let mut parts = footprint.parts;
        parts.sort_by(|a, b| a.center_and_scale[1].total_cmp(&b.center_and_scale[1]));
        let a = parts[0];
        let b = parts[1];
        assert!((b.center_and_scale[1] - a.center_and_scale[1] - 3.).abs() < 1e-5);
        let long_axis = DVec2::new(f64::from(b.axes[0]), f64::from(b.axes[1])).normalize();
        assert!((long_axis.dot(DVec2::from_angle(angle)).abs() - 1.).abs() < 1e-6);
        assert!(b.axes[2].abs().hypot(b.axes[3]) < 0.17);
    }
}
