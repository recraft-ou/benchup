// The nearest triangle writes its compact face ID. Zero is empty paper.
@group(0) @binding(0) var<uniform> transform: vec4<f32>;
struct Surface {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) id: u32,
}
@vertex fn project_face(@location(0) point: vec3<f32>, @location(1) id: u32) -> Surface {
    return Surface(vec4(point.xy * transform.zw + transform.xy, point.z, 1.), id);
}
@fragment fn face_id(surface: Surface) -> @location(0) u32 {
    return surface.id;
}

@group(0) @binding(1) var faces: texture_2d<u32>;
@group(0) @binding(2) var<uniform> selected: u32;
struct Paper {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}
@vertex fn paper_quad(@builtin(vertex_index) i: u32) -> Paper {
    let uv = array<vec2<f32>, 3>(vec2(0.,0.), vec2(2.,0.), vec2(0.,2.))[i];
    return Paper(vec4(uv * vec2(2.,-2.) + vec2(-1.,1.), 0., 1.), uv);
}
@fragment fn highlight(paper: Paper) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(paper.uv * vec2<f32>(textureDimensions(faces)));
    if textureLoad(faces, pixel, 0).x != selected { discard; }
    let x = vec2(1, 0);
    let y = vec2(0, 1);
    let rim = textureLoad(faces, pixel + x, 0).x != selected ||
        textureLoad(faces, pixel - x, 0).x != selected ||
        textureLoad(faces, pixel + y, 0).x != selected ||
        textureLoad(faces, pixel - y, 0).x != selected;
    let alpha = select(0.28, 0.88, rim);
    return vec4(vec3(0., 0.52, 0.51) * alpha, alpha);
}
