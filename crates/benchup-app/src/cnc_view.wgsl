struct Params {
    matrix: mat4x4<f32>,
    flags: vec4<u32>,
}
@group(0) @binding(0) var<uniform> view: Params;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) bary: vec3<f32>,
    @location(2) @interpolate(flat) part: u32,
    @location(3) @interpolate(flat) edges: u32,
    @location(4) @interpolate(flat) selected: u32,
}

@vertex fn project(@location(0) p: vec3<f32>, @location(1) part: u32,
                   @location(2) edges: u32, @location(3) exploded: vec3<f32>,
                   @location(4) selected: u32, @builtin(vertex_index) index: u32) -> Out {
    var out: Out;
    out.position = view.matrix * vec4(mix(p, exploded, bitcast<f32>(view.flags.x)), 1.);
    out.selected = selected;
    // Reserve the near end of the shared depth buffer for the modal.
    if view.flags.w != 0u { out.position.z *= 0.001; }
    out.world = p;
    out.bary = vec3(0.);
    out.bary[index % 3u] = 1.;
    out.part = part;
    out.edges = edges;
    return out;
}

@fragment fn shade(in: Out) -> @location(0) vec4<f32> {
    let n = abs(normalize(cross(dpdx(in.world), dpdy(in.world))));
    let light = 0.64 + dot(n, vec3(0.04,0.21,0.35));
    let dark = view.flags.z != 0u;
    var base = select(vec3(0.96,0.86,0.72), vec3(0.81,0.70,0.55), dark);
    if in.selected != 0u { base = vec3(1.,0.41,0.30); }
    if in.part == view.flags.y { base = vec3(0.24,0.82,0.89); }
    let dist = in.bary / max(fwidth(in.bary), vec3(0.00001));
    let enabled = (vec3(in.edges) & vec3(1u,2u,4u)) != vec3(0u);
    let d = select(vec3(10.),dist,enabled);
    let fill = smoothstep(0.,0.95,min(d.x,min(d.y,d.z)));
    if view.flags.w != 0u {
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
    return vec4(mix(base * 0.36,base * light,fill),1.);
}
