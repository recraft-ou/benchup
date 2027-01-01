struct Params {
    pose: mat4x4<f32>,
    matrix: mat4x4<f32>,
    flags: vec4<u32>,
    style: vec4<u32>,
    background: vec4<f32>,
    light: vec4<f32>,
    eye: vec4<f32>,
    front: vec4<f32>,
}
@group(0) @binding(0) var<uniform> view: Params;

// Matches PreviewLayer::Profile. Bits 3–5 mark cut edges in this layer
// and are unrelated to hardware, motion or the motion path.
const PROFILE_LAYER: u32 = 5u;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) bary: vec3<f32>,
    @location(2) @interpolate(flat) part: u32,
    @location(3) @interpolate(flat) edges: u32,
    @location(4) color: vec4<f32>,
    @location(5) grain: vec3<f32>,
    @location(6) finish: vec4<f32>,
    @location(7) direction: vec3<f32>,
    @location(8) @interpolate(flat) selected: u32,
}

@vertex fn project(@location(0) p: vec3<f32>, @location(1) part: u32,
                   @location(2) edges: u32, @location(3) color: vec4<f32>, @location(4) tag: vec4<f32>,
                   @location(5) grain: vec3<f32>, @location(6) finish: vec4<f32>,
                   @location(7) direction: vec3<f32>, @location(8) exploded: vec3<f32>,
                   @location(9) selected: u32, @builtin(vertex_index) index: u32) -> Out {
    var out: Out;
    let world = select(vec4(p,1.), view.pose * vec4(p,1.), view.flags.w != PROFILE_LAYER && (edges & 8u) != 0u);
    out.position = view.matrix * world;
    if view.flags.w == 0u {
        out.position = view.matrix * vec4(mix(p, exploded, bitcast<f32>(view.flags.x)), 1.);
    }
    if view.flags.w == PROFILE_LAYER { out.position.z *= 0.001; }
    out.selected = selected;
    if (edges & 32u) != 0u && view.flags.w < 2u { out.position = vec4(2.,2.,2.,1.); }
    // Hide the lid without discarding the retained scene or changing its bounds.
    if view.style.w == 1u && (edges & 8u) != 0u { out.position = vec4(2.,2.,2.,1.); }
    out.world = world.xyz;
    out.bary = vec3(0.);
    out.bary[index % 3u] = 1.;
    out.part = part;
    let fitting = view.style.x >> 9u;
    let highlight = fitting != 0u && fitting == (edges >> 9u);
    out.edges = select(edges, edges | 256u, highlight);
    let tagged = (view.style.x & 2u) != 0u;
    let paint = select(color, tag, tagged);
    out.color = select(view.front, paint, paint.a > 0.0);
    out.grain = grain;
    out.finish = select(finish, vec4<f32>(0.), tagged || view.style.z != 0u);
    out.direction = select(vec3<f32>(0.), direction, (view.style.x & 1u) != 0u);
    return out;
}

@fragment fn shade(in: Out) -> @location(0) vec4<f32> {
    let normal = normalize(cross(dpdx(in.world), dpdy(in.world)));
    var light = 0.64 + dot(abs(normal), vec3(0.04,0.21,0.35));
    let dark = view.flags.z != 0u;
    let hovered = view.style.w >= 2u && in.part == view.style.w - 2u && in.part != view.flags.y;
    var base = select(vec3(0.96,0.86,0.72), vec3(0.81,0.70,0.55), dark);
    if in.selected != 0u { base = vec3(1.,0.41,0.30); }
    if in.part == view.flags.y { base = vec3(0.24,0.82,0.89); }
    if view.flags.w != 0u && view.flags.w != PROFILE_LAYER {
        let board_face = (in.edges & (16u | 32u | 64u | 128u | 256u)) == 0u;
        let toward_eye = view.eye.xyz - view.eye.w * in.world;
        let n = select(normal, -normal, dot(normal,toward_eye) < 0.);
        var finish = in.finish;
        if view.light.w > 0. && board_face {
            light = surface_brightness(n, view.light.xyz);
            if finish.w > 0. { finish.w = finish_highlight(finish.w, n, toward_eye, view.light.xyz); }
        }
        let paint = select(in.color.rgb, view.front.rgb, view.style.z >= 2u);
        let lit = floor(paint * light * 255. + vec3<f32>(0.5)) / 255.;
        let surface = finish_color(lit, 1., in.grain, finish);
        let shaded = surface_grain_overlay(surface, lit, in.direction, in.position.w, view.light.w);
        if board_face {
            base = select(shaded, view.background.rgb, view.style.z == 3u);
            light = 1.;
        }
        if (in.edges & 16u) != 0u { base = vec3(0.52,0.57,0.62); }
        if (in.edges & 64u) != 0u { base = vec3(0.93,0.69,0.27); }
        if (in.edges & 128u) != 0u { base = vec3(0.20,0.19,0.18); }
        if (in.edges & 256u) != 0u { base = vec3(1.,0.49,0.36); }
        // Keep the original grain and shading visible through the hover tint.
        if hovered {
            base = mix(base, vec3(1.,0.58,0.40), 0.23);
        }
        if in.part == view.flags.y { base = vec3(1.,0.58,0.45); }
    }
    let dist = in.bary / max(fwidth(in.bary), vec3(0.00001));
    let enabled = (vec3(in.edges) & vec3(1u,2u,4u)) != vec3(0u);
    let d = select(vec3(10.),dist,enabled);
    let distance = min(d.x,min(d.y,d.z));
    let normal_weight = select(1.,view.background.w,view.flags.w!=0u);
    let weight = select(normal_weight,max(normal_weight,2. * view.light.w),hovered);
    let fill = smoothstep(0.,max(0.95,weight*0.8),distance);
    if view.flags.w == PROFILE_LAYER {
        base = select(vec3(0.96,0.83,0.67), vec3(0.86,0.61,0.37), in.part == 1u);
        let wood = select(in.world.xy, in.world.yx, in.part == 1u);
        let phase = (wood.x + in.world.z * 0.8) * 170. + 1.6 * sin(wood.y * 6. + wood.x * 14.);
        let grain = 0.033 * sin(phase) + 0.019 * sin(phase * 2.3);
        let color = mix(base * 0.42,base * (light + grain),fill);
        let cut = (vec3(in.edges) & vec3(8u,16u,32u)) != vec3(0u);
        let rim = select(vec3(10.),dist,cut);
        let accent = 1. - smoothstep(0.65,1.7,min(rim.x,min(rim.y,rim.z)));
        return vec4(mix(color,vec3(0.85,0.24,0.18),select(0.,accent,in.part == view.flags.y)),1.);
    }
    let board = (in.edges & (16u | 32u | 64u | 128u | 256u)) == 0u;
    if board && (view.style.y != 0u || view.style.z == 4u) && distance > 1. {
        // Screen-door transparency keeps the hardware and rear edges visible in one depth pass.
        if view.style.z == 4u || (u32(in.position.x)+u32(in.position.y)*3u)%5u != 0u { discard; }
        base = mix(base,view.background.rgb,0.6);
    }
    let selected = (in.edges & 256u) != 0u || (view.flags.w != 0u && in.part == view.flags.x && board);
    // On a dark modal background, keep a reflected edge on black hardware.
    let sample = view.flags.w >= 3u && dark && (in.edges & 128u) != 0u;
    if sample { base = vec3(0.33,0.34,0.37); }
    var edge = select(base*select(0.36,0.65,view.flags.w!=0u),vec3(0.86,0.20,0.14),selected);
    if hovered && !selected { edge = vec3(1.,0.49,0.32); }
    if sample { edge = vec3(0.56,0.58,0.62); }
    if (in.edges & 32u) != 0u { return vec4(0.93,0.22,0.10,1.); }
    return vec4(mix(edge,base * light,select(fill,1.,weight == 0. && !selected && view.style.z != 4u)),1.);
}

// Only fragments behind a board reach the blend target. Keep each surface
// faint since the front and rear faces of a concealed fitting both contribute.
@fragment fn concealed(in: Out) -> @location(0) vec4<f32> {
    let grad_x = dpdx(in.bary);
    let grad_y = dpdy(in.bary);
    let dist = in.bary / max(abs(grad_x) + abs(grad_y), vec3(0.00001));
    let enabled = (vec3(in.edges) & vec3(1u,2u,4u)) != vec3(0u);
    let d = select(vec3(100.), dist, enabled);
    let i = select(select(2u, 1u, d.y < d.z), 0u, d.x < min(d.y,d.z));
    let scale = view.background.w;
    // Walk along the dominant screen axis of the nearest real edge.
    let along = select(in.position.y, in.position.x, abs(grad_y[i]) > abs(grad_x[i]));
    let dash = fract(along / (7. * scale)) < 0.56;
    let line = (1. - smoothstep(0.1, 1.15, d[i] / scale)) * select(0., 1., dash);
    if (in.edges & 32u) != 0u { return vec4(0.93,0.22,0.10,0.14); }
    return vec4(mix(vec3(0.18,0.23,0.29), vec3(0.08,0.11,0.14), line), 0.12 + 0.38 * line);
}
