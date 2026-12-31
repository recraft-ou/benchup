struct Uniform {
    matrix: mat4x4<f32>,
    pivot_and_floor: vec4<f32>,
    scale_and_opacity: vec4<f32>,
    section_and_explosion: vec4<f32>,
}

@group(0) @binding(0) var<uniform> settings: Uniform;

struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) point: vec2<f32>,
    @location(1) xy: vec2<f32>,
    @location(2) @interpolate(flat) inner: vec2<f32>,
    @location(3) @interpolate(flat) opacity: f32,
}

@vertex
fn vertex_main(
    @builtin(vertex_index) index: u32,
    @location(0) center_and_scale: vec4<f32>,
    @location(1) axes: vec4<f32>,
    @location(2) inner: vec2<f32>,
    @location(3) offset: vec3<f32>,
) -> Vertex {
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    );
    let point = corners[index];
    let scale = select(vec3<f32>(1.0), settings.scale_and_opacity.xyz, center_and_scale.w != 0.0);
    let pivot = settings.pivot_and_floor.xyz;
    let center = pivot + (center_and_scale.xyz - pivot) * scale
        + offset * settings.section_and_explosion.w;
    let x = axes.xy * scale.xy;
    let y = axes.zw * scale.xy;
    let floor = settings.pivot_and_floor.w;
    let height = max(center.z - floor, 0.0);
    // As a part lifts off the floor, spread its footprint in both directions.
    // A long, thin rail covers little of the sky seen from the floor below it.
    let extent = max(vec2<f32>(length(x), length(y)), vec2<f32>(1e-6));
    // Give even a grounded foot a soft fringe visible outside its silhouette.
    let penumbra = height * 0.75 + 0.55 * min(extent.x, extent.y);
    let outer = extent + penumbra;
    let fraction = extent / outer;
    let xy = center.xy + point.x * x / fraction.x + point.y * y / fraction.y;
    let core = max(extent * inner - penumbra, vec2<f32>(0.0)) / outer;
    // The mask retains the strongest caster, so several narrow seat slats
    // cannot reinforce one another. Keep their diffuse coverage visible while
    // fading pieces whose entire footprint is small relative to their height.
    let angular_extent = extent / (extent + height * 0.75);
    let diffuse = pow(angular_extent.x * angular_extent.y, 0.4);
    let far_fade = smoothstep(0.05, 0.35, max(angular_extent.x, angular_extent.y));
    let strength = settings.scale_and_opacity.w * diffuse * far_fade;
    let opacity = select(0.0, strength, center.z <= settings.section_and_explosion.z);
    return Vertex(settings.matrix * vec4<f32>(xy, floor, 1.0), point, xy, core, opacity);
}

@fragment
fn fragment_main(vertex: Vertex) -> @location(0) vec4<f32> {
    if any(vertex.xy > settings.section_and_explosion.xy) {
        discard;
    }
    let coverage = vec2<f32>(1.0) - smoothstep(vertex.inner, vec2<f32>(1.0), abs(vertex.point));
    return vec4<f32>(vertex.opacity * coverage.x * coverage.y, 0.0, 0.0, 1.0);
}

@group(0) @binding(1) var mask: texture_2d<f32>;

struct CompositeVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn composite_vertex(@builtin(vertex_index) index: u32) -> CompositeVertex {
    let uv = array<vec2<f32>, 3>(vec2<f32>(0, 0), vec2<f32>(2, 0), vec2<f32>(0, 2))[index];
    return CompositeVertex(vec4<f32>(uv * vec2<f32>(2, -2) + vec2<f32>(-1, 1), 0, 1), uv);
}

@fragment
fn composite_fragment(vertex: CompositeVertex) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(vertex.uv * vec2<f32>(textureDimensions(mask)));
    return vec4<f32>(0.0, 0.0, 0.0, textureLoad(mask, pixel, 0).r);
}
