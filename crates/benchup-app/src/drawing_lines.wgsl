// Geometry lives in model projection coordinates. Pan, zoom and placement
// affect only this packet. The grid is one procedural quad, never PDF ink.
struct Params {
    viewport: vec4<f32>, // width, height, physical pixels per point, paper zoom
    transform: vec4<f32>, // origin, path scale or cell size, visible grid stride (0 for paths)
    highlight: vec4<f32>, // RGB, screen-space stroke width (0 for paper content)
}
@group(0) @binding(0) var<uniform> params: Params;
struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) line: vec3<f32>,
}
@vertex fn vertex_main(@builtin(vertex_index) i: u32,
    @location(0) ends: vec4<f32>, @location(1) style: vec2<f32>) -> Out {
    let corner = array<vec2<f32>, 6>(vec2(0.,0.),vec2(1.,0.),vec2(1.,1.),
        vec2(0.,0.),vec2(1.,1.),vec2(0.,1.))[i];
    let scale = params.transform.z;
    let origin = params.transform.xy;
    let delta = (ends.zw - ends.xy) * scale;
    let len = max(length(delta), 0.00001);
    let dir = delta / len;
    let width = select(style.x * params.viewport.w, params.highlight.w, params.highlight.w > 0.);
    let half_width = max(0.45 / params.viewport.z, width * 0.5);
    let margin = half_width + 1. / params.viewport.z;
    var out: Out;
    out.local = mix(vec2(-margin), vec2(len + margin, margin), corner);
    out.line = vec3(len, half_width, style.y);
    var pos = origin + ends.xy * scale + dir * out.local.x + vec2(-dir.y, dir.x) * out.local.y;
    if params.transform.w > 0. {
        pos = corner * params.viewport.xy;
        out.local = pos - origin;
    }
    out.position = vec4(pos / params.viewport.xy * vec2(2., -2.) + vec2(-1., 1.), 0., 1.);
    return out;
}
@fragment fn fragment_main(in: Out) -> @location(0) vec4<f32> {
    let px = params.viewport.z;
    let step = params.transform.w;
    if step > 0. {
        let cell = round(in.local / step);
        let dist = length(in.local - cell * step);
        // Scale both dot sizes with the sheet. Limit their footprint on
        // fine grids and keep at least one physical pixel for antialiasing.
        let major = all(cell == round(cell / 5.) * 5.);
        let zoom = params.viewport.w;
        let cell_size = params.transform.z;
        let base = max(0.5 / px, min(1.20 * zoom, 0.14 * cell_size));
        let radius = base * select(1., 1.55 / 1.20, major);
        let opacity = mix(0.48, 0.63, smoothstep(5., 16., cell_size / zoom)) + select(0., 0.13, major);
        let alpha = opacity * clamp(0.5 + (radius - dist) * px, 0., 1.);
        return vec4(vec3(0.25, 0.45, 0.53) * alpha, alpha);
    }
    if params.highlight.w > 0. {
        // Butt ends keep the solid part from bleeding across an occlusion.
        if in.local.x < 0. || in.local.x > in.line.x { discard; }
        if in.line.z > 0. {
            // Fit whole periods so even a short hidden span has a gap.
            let cycles = max(1., round(in.line.x / 9.));
            if abs(fract(in.local.x * cycles / in.line.x) - 0.5) < 0.21 { discard; }
        }
        let alpha = clamp(0.5 + (in.line.y - abs(in.local.y)) * px, 0., 1.);
        return vec4(params.highlight.rgb * alpha, alpha);
    }
    let dist = length(vec2(max(max(-in.local.x, in.local.x - in.line.x), 0.), in.local.y));
    // Negative styles carry the dash period of red leaders and outlines in paper
    // points. These remain red even when model back edges are switched off.
    if in.line.z < 0. {
        let along = clamp(in.local.x, 0., in.line.x);
        if fract(along / (-in.line.z * params.viewport.w)) > 0.6001 { discard; }
        let alpha = clamp(0.5 + (in.line.y - dist) * px, 0., 1.);
        return vec4(vec3(211., 49., 42.) / 255. * alpha, alpha);
    }
    let dash = in.line.z > 0.;
    if dash && fract(in.local.x / (5. * params.viewport.w)) > 0.6 { discard; }
    let alpha = clamp(0.5 + (in.line.y - dist) * px, 0., 1.) * select(1., 0.5, dash);
    return vec4(vec3(0.15, 0.20, 0.17) * alpha, alpha);
}
