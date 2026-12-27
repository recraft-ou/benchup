struct EdgeVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) lateral: f32,
    @location(2) shadow_color: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) dash_phase: f32,
    @location(5) grain: vec4<f32>,
    @location(6) @interpolate(flat) finish: vec4<f32>,
    @location(7) @interpolate(flat) srgb: u32,
    @location(8) @interpolate(flat) effect: f32,
}

fn edge_vertex(position: vec3<f32>, color: vec4<f32>, lateral: f32, shadow_color: vec4<f32>, dash_phase: f32, grain: vec4<f32>, finish: vec4<f32>, srgb: u32, effect: f32) -> EdgeVertex {
    var output: EdgeVertex;
    output.position = vec4<f32>(position, 1.0);
    output.color = color;
    output.lateral = lateral;
    output.dash_phase = dash_phase;
    output.shadow_color = shadow_color;
    output.grain = grain;
    output.finish = finish;
    output.srgb = srgb;
    output.effect = effect;
    output.uv = position.xy * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5);
    return output;
}

fn edge_vertex_srgb(position: vec3<f32>, color: vec4<f32>, lateral: f32,
    shadow_color: vec4<f32>, dash_phase: f32, effect: f32) -> EdgeVertex {
    let linear = finish_srgb_to_linear(color.rgb);
    let shadow_linear = finish_srgb_to_linear(shadow_color.rgb);
    return edge_vertex(position, vec4<f32>(linear, color.a), lateral,
        vec4<f32>(shadow_linear, shadow_color.a), dash_phase, vec4<f32>(0.0), vec4<f32>(0.0), 1u, effect);
}

@vertex
fn vertex_main(@location(0) position: vec3<f32>, @location(1) color: vec4<f32>, @location(2) lateral: f32,
    @location(3) shadow_color: vec4<f32>, @location(4) dash_phase: f32, @location(7) effect: f32) -> EdgeVertex {
    return edge_vertex(position, color, lateral, shadow_color, dash_phase, vec4<f32>(0.0), vec4<f32>(0.0), 0u, effect);
}

@vertex
fn vertex_main_srgb(@location(0) position: vec3<f32>, @location(1) color: vec4<f32>, @location(2) lateral: f32,
    @location(3) shadow_color: vec4<f32>, @location(4) dash_phase: f32, @location(7) effect: f32) -> EdgeVertex {
    return edge_vertex_srgb(position, color, lateral, shadow_color, dash_phase, effect);
}

@vertex
fn vertex_material(@location(0) position: vec3<f32>, @location(1) color: vec4<f32>, @location(2) lateral: f32,
    @location(3) shadow_color: vec4<f32>, @location(4) dash_phase: f32,
    @location(5) grain: vec4<f32>, @location(6) finish: vec4<f32>, @location(7) effect: f32) -> EdgeVertex {
    return edge_vertex(position, color, lateral, shadow_color, dash_phase, grain, finish, 0u, effect);
}

@vertex
fn vertex_material_srgb(@location(0) position: vec3<f32>, @location(1) color: vec4<f32>, @location(2) lateral: f32,
    @location(3) shadow_color: vec4<f32>, @location(4) dash_phase: f32,
    @location(5) grain: vec4<f32>, @location(6) finish: vec4<f32>, @location(7) effect: f32) -> EdgeVertex {
    // Finish shading uses the same color space as in the retained shader.
    if grain.w > 0.0 {
        return edge_vertex(position, color, lateral, shadow_color, dash_phase, grain, finish, 1u, effect);
    }
    return edge_vertex_srgb(position, color, lateral, shadow_color, dash_phase, effect);
}

fn stroke_coverage(input: EdgeVertex) -> f32 {
    // The CPU expands the strip by this pixel footprint, including diagonals.
    // Limit subpixel strokes to their true coverage rather than darkening them.
    let gradient = max(fwidth(input.lateral), 0.0001);
    let peak = min(1.0, 2.0 / gradient - 1.0);
    let coverage = clamp((1.0 - abs(input.lateral)) / gradient, 0.0, peak);
    // The same discard mask is used for color and depth, so gaps cannot
    // occlude other geometry. Negative phase marks ordinary solid strokes.
    let dash = select(1.0, 0.0, input.dash_phase >= 0.0 && fract(input.dash_phase) > 0.5);
    return coverage * dash;
}

@fragment
fn fragment_edge_depth(input: EdgeVertex) -> @location(0) vec4<f32> {
    // Resolve the entire visible footprint, including the antialias fringe.
    // Otherwise rear selection strokes leak through the fringe of nearer edges.
    // Screen overlays and translucent strokes do not occlude world geometry.
    let coverage = stroke_coverage(input);
    if input.position.z <= 0.0 || input.position.z >= 1.0 ||
       input.color.a < 1.0 || coverage < 0.001 { discard; }
    return vec4<f32>(0.0);
}

// Solid strokes use -1 and dashed strokes use positive phases. More
// negative phases encode the position along a constrained edge in 16 pt units.
fn stroke_ink(input: EdgeVertex) -> vec4<f32> {
    if input.dash_phase > -1.5 { return input.color; }
    let d = length(vec2<f32>((fract(input.dash_phase + 0.5)-0.5)*16.0, input.lateral*3.2));
    let blue = vec3<f32>(0.035,0.39,1.0);
    let rgb = select(blue,finish_srgb_to_linear(blue),input.srgb != 0u);
    let dot_color = mix(rgb,vec3<f32>(1.0),smoothstep(1.6,2.2,d));
    return mix(input.color,vec4<f32>(dot_color,1.0),1.0-smoothstep(2.15,2.75,d));
}

@fragment
fn fragment_main(input: EdgeVertex) -> @location(0) vec4<f32> {
    let coverage = stroke_coverage(input);
    if coverage < 0.001 { discard; }
    return stroke_ink(input) * coverage;
}

fn shade_finish(input: EdgeVertex, color: vec4<f32>, shadow: f32) -> vec4<f32> {
    let p = input.grain.xyz / max(input.grain.w, 0.000000001);
    let dx = dpdx(input.grain);
    let dy = dpdy(input.grain);
    let px = dpdx(p.xy);
    let py = dpdy(p.xy);
    let footprint = fwidth(p);
    if all(input.finish.xyz == vec3<f32>(254.0 / 255.0, 1.0, 254.0 / 255.0)) {
        let coverage = grain_direction_coverage(input.grain, dx, dy, input.finish.w * 8.0);
        if coverage < 0.001 { discard; }
        var ink = input.color.rgb;
        if input.srgb != 0u { ink = finish_srgb_to_linear(ink); }
        return vec4<f32>(ink, input.color.a) * coverage;
    }
    let rgb = finish_color_with_derivatives(color.rgb, color.a, p,
        vec4<f32>(input.finish.xyz, input.finish.w * (1.0 - shadow * 0.65)), px, py, footprint);
    if input.srgb != 0u { return vec4<f32>(finish_srgb_to_linear(rgb), color.a); }
    return vec4<f32>(rgb, color.a);
}

@fragment
fn fragment_material_faces(input: EdgeVertex) -> @location(0) vec4<f32> {
    let coverage = stroke_coverage(input);
    let color = shade_finish(input, input.color, 0.0);
    if coverage < 0.001 { discard; }
    return color * coverage;
}

// Multisample a scalar shadow mask, then shade the original single-sample
// receiving faces. Neither face silhouettes nor viewport strokes are resolved.
@group(0) @binding(0) var shadow_mask: texture_2d<f32>;
@group(0) @binding(1) var shadow_sampler: sampler;

@fragment
fn fragment_mask_base(input: EdgeVertex) -> @location(0) vec4<f32> {
    // Shadow receivers are replaced by their lit/shaded partitions in the
    // coverage pass. Never put their overlapping original depth in this mask.
    if input.shadow_color.a > 0.0 { discard; }
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
}

@fragment
fn fragment_mask_shadow(input: EdgeVertex) -> @location(0) vec4<f32> {
    return input.color;
}

@fragment
fn fragment_shadow_faces(input: EdgeVertex) -> @location(0) vec4<f32> {
    let coverage = textureSample(shadow_mask, shadow_sampler, input.uv).r;
    return mix(input.color, input.shadow_color, coverage * select(0.0, 1.0, input.shadow_color.a > 0.0));
}

@fragment
fn fragment_material_shadow_faces(input: EdgeVertex) -> @location(0) vec4<f32> {
    let coverage = textureSample(shadow_mask, shadow_sampler, input.uv).r;
    let amount = coverage * select(0.0, 1.0, input.shadow_color.a > 0.0);
    return shade_finish(input, mix(input.color, input.shadow_color, amount), amount);
}

// Precision display modes retain their projected buffers too. Face fragments
// combine live animation and reference-volume bounds without new geometry;
// ordinary rendering and offscreen masks keep their existing binding layouts.
struct AgentEffect {
    parameters: vec4<f32>, size: vec4<f32>,
    volume_inverse: mat4x4<f32>, volume_depth: vec4<f32>,
    volume_low: vec4<f32>, volume_high: vec4<f32>,
}
@group(0) @binding(2) var<uniform> agent_effect: AgentEffect;
fn active_stamp(stamp: f32) -> f32 {
    // Old retained vertices must not reassemble when the timer wraps later.
    return select(min(stamp, -1.0), stamp, agent_effect.size.z > 0.0);
}
fn animated_color(input: EdgeVertex, color: vec4<f32>) -> vec4<f32> {
    return agent_surface(color, active_stamp(input.effect), input.uv, agent_effect.size.xy, agent_effect.parameters);
}
fn projected_face_color(input: EdgeVertex, color: vec4<f32>) -> vec4<f32> {
    let animated = animated_color(input, color);
    if agent_effect.volume_low.w == 0.0 { return animated; }
    var depth = input.position.z;
    if agent_effect.volume_depth.w != 0.0 {
        depth = agent_effect.volume_depth.x + (depth - agent_effect.volume_depth.z) * agent_effect.volume_depth.y / 0.8;
    }
    let world = agent_effect.volume_inverse * vec4<f32>(input.uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), depth, 1.0);
    return reference_overflow_tint(animated, world.xyz / world.w,
        agent_effect.volume_low, agent_effect.volume_high, agent_effect.size.w != 0.0);
}
@fragment fn fragment_faces_effect(input: EdgeVertex) -> @location(0) vec4<f32> {
    let coverage = stroke_coverage(input);
    if coverage < 0.001 { discard; }
    return projected_face_color(input, input.color) * coverage;
}
@fragment fn fragment_main_effect(input: EdgeVertex) -> @location(0) vec4<f32> {
    let coverage = stroke_coverage(input);
    if coverage < 0.001 { discard; }
    return animated_color(input, stroke_ink(input)) * coverage;
}
@fragment fn fragment_edge_depth_effect(input: EdgeVertex) -> @location(0) vec4<f32> {
    let coverage = stroke_coverage(input);
    if input.position.z <= 0.0 || input.position.z >= 1.0 || input.color.a < 1.0 || coverage < 0.001 { discard; }
    if agent_reveal(active_stamp(input.effect), agent_effect.parameters.x, input.uv, agent_effect.size.xy) < 0.0 { discard; }
    return vec4<f32>(0.0);
}
@fragment fn fragment_material_faces_effect(input: EdgeVertex) -> @location(0) vec4<f32> {
    let coverage = stroke_coverage(input);
    let color = shade_finish(input, input.color, 0.0);
    if coverage < 0.001 { discard; }
    return projected_face_color(input, color) * coverage;
}
@fragment fn fragment_shadow_faces_effect(input: EdgeVertex) -> @location(0) vec4<f32> {
    let coverage = textureSample(shadow_mask, shadow_sampler, input.uv).r;
    let color = mix(input.color, input.shadow_color, coverage * select(0.0, 1.0, input.shadow_color.a > 0.0));
    return projected_face_color(input, color);
}
@fragment fn fragment_material_shadow_faces_effect(input: EdgeVertex) -> @location(0) vec4<f32> {
    let coverage = textureSample(shadow_mask, shadow_sampler, input.uv).r;
    let amount = coverage * select(0.0, 1.0, input.shadow_color.a > 0.0);
    let color = shade_finish(input, mix(input.color, input.shadow_color, amount), amount);
    return projected_face_color(input, color);
}
