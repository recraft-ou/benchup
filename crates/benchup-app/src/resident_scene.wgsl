struct Camera {
    matrix: mat4x4<f32>,
    shadow_matrix: mat4x4<f32>,
    shadow_params: vec4<f32>,
    plane_matrix: mat4x4<f32>,
    eye: vec4<f32>,
    light: vec4<f32>,
    direction: vec4<f32>,
    viewport: vec4<f32>,
    flags: vec4<f32>,
    interaction: vec4<u32>,
    face_selected: vec4<f32>,
    face_hovered: vec4<f32>,
    face_inactive: vec4<f32>,
    edge_selected: vec4<f32>,
    edge_hovered: vec4<f32>,
    edge_inactive: vec4<f32>,
    edge_muted: vec4<f32>,
    edge_normal: vec4<f32>,
    marker_fill: vec4<f32>,
    scale_pivot: vec4<f32>,
    scale_factors: vec3<f32>,
    joint_first: u32,
    joint_offset: vec3<f32>,
    joint_second: u32,
    agent_effect: vec4<f32>,
    volume_low: vec4<f32>,
    volume_high: vec4<f32>,
    joint_colors: array<vec4<f32>, 2>,
    explosion: vec4<f32>,
    assembly_pose: mat4x4<f32>,
}
@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var interaction_states: texture_2d<u32>;
fn slot_state(slot: u32) -> u32 {
    return textureLoad(interaction_states,vec2<i32>(i32(slot%512u),i32(slot/512u)),0).x;
}
fn interaction_state(pair: vec2<u32>) -> u32 {
    let owner=slot_state(pair.x);
    let own=slot_state(pair.y);
    var state=owner|own;
    if camera.interaction.x != 0u && camera.interaction.x == pair.y {state|=2u;}
    if (state&8u)!=0u && !checking_design() && !focusing_constraint() {state|=2u;}
    return state;
}
// In Checks the outliner bit means an open issue. Only an explicit
// inspection sets the selection bit. Neither changes the retained geometry.
fn checking_design() -> bool {
    return (camera.interaction.w & 16u) != 0u;
}
fn focusing_constraint() -> bool {
    return (camera.interaction.w & 32u) != 0u;
}
fn solid_sidebar_hover(state: u32) -> bool {
    return (camera.interaction.w & 8u) != 0u && (state & 8u) != 0u;
}
fn agent_stamp(pair: vec2<u32>) -> f32 {
    let own = slot_state(pair.y);
    let owner = slot_state(pair.x);
    let state = select(owner, own, (own&128u)!=0u);
    return select(-1.0, f32(state>>8u)*0.001, (state&128u)!=0u);
}
fn agent_uv(clip: vec3<f32>) -> vec2<f32> {
    return clip.xy / clip.z * vec2<f32>(0.5,-0.5) + vec2<f32>(0.5);
}
fn agent_color(color: vec4<f32>, stamp: f32, clip: vec3<f32>) -> vec4<f32> {
    return agent_surface(color, stamp, agent_uv(clip), camera.viewport.xy, camera.agent_effect);
}
fn preview_factors(state: u32) -> vec3<f32> {
    return select(vec3<f32>(1.0), camera.scale_factors.xyz,
        camera.scale_pivot.w > 0.0 && (state&1u)!=0u);
}
fn moving_part(state: u32) -> bool {
    return (camera.interaction.w & 64u) != 0u && (state & 256u) != 0u;
}
fn hidden_part(state: u32) -> bool {
    return moving_part(state) && (camera.interaction.w & 128u) != 0u;
}
fn preview_vector(v: vec3<f32>, state: u32) -> vec3<f32> {
    if moving_part(state) { return (camera.assembly_pose * vec4<f32>(v, 0.0)).xyz; }
    return v;
}
fn preview_point(point: vec3<f32>, state: u32, owner: u32) -> vec3<f32> {
    if moving_part(state) { return (camera.assembly_pose * vec4<f32>(point, 1.0)).xyz; }
    if camera.explosion.x != 0.0 && owner != 0u {
        let start = u32(camera.explosion.y) + owner * 3u;
        let bits = vec3<u32>(slot_state(start), slot_state(start + 1u), slot_state(start + 2u));
        return point + bitcast<vec3<f32>>(bits) * camera.explosion.x;
    }
    let sign = select(0.0, 1.0, owner == camera.joint_first) - select(0.0, 1.0, owner == camera.joint_second);
    let offset = camera.joint_offset * select(0.0, sign, owner != 0u);
    return offset + select(point, camera.scale_pivot.xyz + (point-camera.scale_pivot.xyz)*camera.scale_factors.xyz,
        camera.scale_pivot.w > 0.0 && (state&1u)!=0u);
}
fn joint_role_color(owner: u32) -> vec4<f32> {
    if owner == 0u { return vec4<f32>(0.0); }
    if owner == camera.joint_first { return camera.joint_colors[0]; }
    if owner == camera.joint_second { return camera.joint_colors[1]; }
    return vec4<f32>(0.0);
}
fn view_toward_eye(point: vec3<f32>) -> vec3<f32> {
    return mix(camera.eye.xyz - point,
        camera.direction.xyz * max(camera.direction.w, 0.005), camera.flags.y);
}
// Keep face IDs and exact depth bits in an integer color target: the GLSL
// backend cannot translate textureLoad from a depth texture.
@group(1) @binding(0) var visible_faces: texture_2d<u32>;
@group(1) @binding(1) var sunlight: texture_2d<u32>;
struct Output {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) lateral: f32,
    @location(2) center: vec3<f32>,
    @location(3) @interpolate(flat) faces: vec4<u32>,
    @location(4) review_dash: vec2<f32>,
    @location(7) @interpolate(flat) stamp: f32,
    @location(8) clip: vec3<f32>,
}
struct FaceOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(3) @interpolate(flat) faces: vec4<u32>,
    @location(4) shadow: vec3<f32>,
    @location(7) @interpolate(flat) stamp: f32,
    @location(8) clip: vec3<f32>,
    @location(5) grain: vec3<f32>,
    @location(6) @interpolate(flat) finish: vec4<f32>,
    @location(9) world: vec3<f32>,
    @location(10) direction: vec3<f32>,
}
fn target_color(color: vec4<f32>) -> vec4<f32> {
    if camera.flags.x == 0.0 { return color; }
    let linear = finish_srgb_to_linear(color.rgb);
    return vec4<f32>(linear, color.a);
}
fn surface_vertex(position: vec3<f32>, normal: vec3<f32>, anchor: vec3<f32>, color: vec4<f32>,
    face_id: u32, interaction: vec2<u32>, grain: vec3<f32>, finish: vec4<f32>) -> FaceOutput {
    let state=interaction_state(interaction);
    let solid_hover = solid_sidebar_hover(state);
    let factors=preview_factors(state);
    var n = normalize(preview_vector(normal / factors, state));
    let toward_eye = view_toward_eye(preview_point(anchor,state,interaction.x));
    if dot(n, toward_eye) < 0.0 { n = -n; }
    var material=color;
    var surface=finish;
    let role = joint_role_color(interaction.x);
    let tint = select(1.0, 0.22, any(finish != vec4<f32>(0.0)));
    if checking_design() && (state&8u)!=0u {
        if (state&1u)!=0u {
            let amount = select(0.48, 0.66, (state&2u)!=0u);
            material=vec4<f32>(mix(color.rgb, camera.face_selected.rgb, amount), color.a);
        } else if (state&2u)!=0u {
            material=vec4<f32>(mix(color.rgb, camera.edge_hovered.rgb, 0.32), color.a);
        }
    } else if (state&4u)==0u && (state&8u)==0u {
        material=camera.face_inactive;
        surface=vec4<f32>(0.0);
    } else if (state&32u)!=0u {
        material=vec4<f32>(220.0/255.0,91.0/255.0,76.0/255.0,1.0);
        surface=vec4<f32>(0.0);
    } else if solid_hover {
        material = camera.face_hovered;
        surface = vec4<f32>(0.0);
    } else if role.a > 0.0 {
        material = vec4<f32>(mix(color.rgb, role.rgb, role.a), color.a);
    } else if (state&1u)!=0u {
        material=mix(color, camera.face_selected, tint);
    } else if (state&2u)!=0u {
        material=mix(color, camera.face_hovered, tint);
    }
    if focusing_constraint() && (state&8u)==0u {
        material = vec4<f32>(mix(material.rgb, camera.edge_muted.rgb, 0.6), material.a);
        surface = vec4<f32>(0.0);
    }
    if surface.w > 0.0 {
        surface.w = finish_highlight(surface.w, n, toward_eye, camera.light.xyz);
    }
    let brightness = select(surface_brightness(n, camera.light.xyz), 1.0, camera.flags.z != 0.0);
    let shaded = vec4<f32>(floor(material.rgb * brightness * 255.0 + vec3<f32>(0.5)) / 255.0, material.a);
    var output: FaceOutput;
    output.position = camera.matrix * vec4<f32>(preview_point(position,state,interaction.x),1.0);
    output.world = preview_point(position,state,interaction.x);
    if hidden_part(state) || ((state&64u)!=0u && (camera.interaction.w&4u)==0u)
        || (camera.interaction.y!=0u && (state&4u)==0u && !solid_hover) {
        output.position=vec4<f32>(2.0,2.0,2.0,1.0);
    }
    output.stamp = agent_stamp(interaction);
    output.clip = output.position.xyw;
    output.color = shaded;
    output.shadow = (camera.shadow_matrix * vec4<f32>(preview_point(position,state,interaction.x),1.0)).xyz;
    output.direction = vec3<f32>(0.0);
    output.grain = grain;
    output.finish = surface;
    output.faces = vec4<u32>(face_id,0u,0u,0u);
    return output;
}
@vertex
fn face_vertex(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>,
    @location(2) anchor: vec3<f32>, @location(3) color: vec4<f32>, @location(4) face_id: u32,
    @location(5) interaction: vec2<u32>) -> FaceOutput {
    return surface_vertex(position, normal, anchor, color, face_id, interaction, vec3<f32>(0.0), vec4<f32>(0.0));
}
@vertex
fn material_vertex(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>,
    @location(2) anchor: vec3<f32>, @location(3) color: vec4<f32>, @location(4) face_id: u32,
    @location(5) interaction: vec2<u32>, @location(6) grain: vec3<f32>,
    @location(7) finish: vec4<f32>, @location(8) direction: vec3<f32>) -> FaceOutput {
    var output = surface_vertex(position, normal, anchor, color, face_id, interaction, grain, finish);
    output.direction = direction;
    return output;
}
@vertex
fn shadow_vertex(@location(0) position: vec3<f32>, @location(4) face_id: u32,
    @location(5) interaction: vec2<u32>) -> Output {
    var output: Output;
    let state=interaction_state(interaction);
    output.position = camera.shadow_matrix * vec4<f32>(preview_point(position,state,interaction.x),1.0);
    if hidden_part(state) || ((slot_state(interaction.y)&64u)!=0u && (camera.interaction.w&4u)==0u) {
        output.position=vec4<f32>(2.0,2.0,2.0,1.0);
    }
    output.faces = vec4<u32>(face_id,0u,0u,0u);
    output.stamp = -2.0;
    output.clip = output.position.xyw;
    return output;
}
// Evaluate the receiving plane at each shadow texel rather than adding a large
// slope bias. Coplanar faces stay lit and contact shadows stay attached.
fn shadow_coverage(input: FaceOutput) -> f32 {
    let coord = input.shadow * vec3<f32>(0.5,-0.5,1.0) + vec3<f32>(0.5,0.5,0.0);
    let normal = cross(dpdx(coord),dpdy(coord));
    var slope = vec2<f32>(0.0);
    if abs(normal.z) > 0.000000000001 { slope = -normal.xy / normal.z; }
    if camera.shadow_params.x <= 0.0 { return 0.0; }
    let size = vec2<i32>(textureDimensions(sunlight));
    let texel = coord.xy * vec2<f32>(size) - vec2<f32>(0.5);
    let center = vec2<i32>(floor(texel + vec2<f32>(0.5)));
    let radius = select(0,1,camera.shadow_params.y > 0.0);
    var covered = 0.0;
    var weight = 0.0;
    for(var y = -radius; y <= radius; y++) {
        for(var x = -radius; x <= radius; x++) {
            let pixel = center + vec2<i32>(x,y);
            let w = select(1.0, max(0.0,1.5-abs(f32(pixel.x)-texel.x)) *
                max(0.0,1.5-abs(f32(pixel.y)-texel.y)), radius != 0);
            weight += w;
            if any(pixel < vec2<i32>(0)) || any(pixel >= size) { continue; }
            let caster = textureLoad(sunlight,pixel,0).xy;
            let uv = (vec2<f32>(pixel)+vec2<f32>(0.5))/vec2<f32>(size);
            let receiver = coord.z + dot(slope,uv-coord.xy);
            if caster.x != 0u && caster.x != input.faces.x &&
                bitcast<f32>(caster.y) < receiver - camera.shadow_params.z { covered += w; }
        }
    }
    return covered / max(weight,0.0001);
}
@fragment
fn x_ray_color(input: FaceOutput) -> @location(0) vec4<f32> {
    return target_color(input.color) * 0.18;
}
@fragment
fn face_color(input: FaceOutput) -> @location(0) vec4<f32> {
    let amount = shadow_coverage(input);
    let dark = floor(input.color.rgb * (1.0-camera.shadow_params.x) * 255.0 + vec3<f32>(0.5))/255.0;
    let rgb = mix(input.color.rgb,dark,amount);
    let color = agent_color(vec4<f32>(rgb, input.color.a), input.stamp, input.clip);
    return reference_overflow_tint(target_color(color), input.world, camera.volume_low, camera.volume_high, camera.flags.x != 0.0);
}
@fragment
fn material_color(input: FaceOutput) -> @location(0) vec4<f32> {
    let amount = shadow_coverage(input);
    let dark = floor(input.color.rgb * (1.0-camera.shadow_params.x) * 255.0 + vec3<f32>(0.5))/255.0;
    let rgb = mix(input.color.rgb,dark,amount);
    let finish = vec4<f32>(input.finish.xyz, input.finish.w * (1.0 - amount * camera.shadow_params.x));
    var surface = finish_color(rgb, input.color.a, input.grain, finish);
    surface = surface_grain_overlay(surface, input.color.rgb, input.direction, input.position.w, camera.viewport.z);
    let color = agent_color(vec4<f32>(surface, input.color.a), input.stamp, input.clip);
    return reference_overflow_tint(target_color(color), input.world, camera.volume_low, camera.volume_high, camera.flags.x != 0.0);
}
// Offset depth only across the actual incident face, never its extension past
// a silhouette. Using homogeneous planes also works at near-plane crossings.
fn face_depth_offset(a: vec3<f32>, normal: vec3<f32>, inward: vec3<f32>, clip: vec4<f32>, offset: vec2<f32>, face: u32) -> f32 {
    if dot(normal,normal) == 0.0 { return 0.0; }
    if (camera.interaction.w&2u)!=0u && (camera.interaction.w&4u)==0u && (slot_state(face)&64u)!=0u {return 0.0;}
    let delta = camera.matrix * vec4<f32>(inward,0.0);
    let direction = delta.xy * clip.w - clip.xy * delta.w;
    if dot(direction,offset) < -0.0000001 { return 0.0; }
    let plane = camera.plane_matrix * vec4<f32>(normal,-dot(normal,a));
    if abs(plane.z) < 0.0000000001 { return 0.0; }
    let depth_offset = -dot(plane.xy, offset) / plane.z;
    // The face and its ink strip snap independently to the rasterizer's
    // subpixel grid. Account for that screen-space error on the incident
    // plane; hidden_center still tests the original, unbiased centerline.
    let ndc_per_pixel = 2.0 / (camera.viewport.xy * camera.viewport.z);
    let raster_error = dot(abs(plane.xy / plane.z), ndc_per_pixel) / 128.0;
    return min(0.0, depth_offset - raster_error);
}
@vertex
fn edge_vertex(@location(0) world_a: vec3<f32>, @location(1) world_b: vec3<f32>,
    @location(2) normal0: vec3<f32>, @location(3) inward0: vec3<f32>,
    @location(4) normal1: vec3<f32>, @location(5) inward1: vec3<f32>,
    @location(6) normal2: vec3<f32>, @location(7) inward2: vec3<f32>,
    @location(8) normal3: vec3<f32>, @location(9) inward3: vec3<f32>,
    @location(10) color: vec4<f32>, @location(11) width: f32, @location(12) faces: vec4<u32>, @location(13) interaction: vec2<u32>,
    @location(14) silhouette_only: u32,
    @builtin(vertex_index) vertex: u32) -> Output {
    let state=interaction_state(interaction);
    let wireframe = width == -3.0;
    var output: Output;
    let stroke_active=(state&35u)!=0u || (checking_design() && (state&8u)!=0u);
    let solid_hover=solid_sidebar_hover(state);
    let outside=camera.interaction.y!=0u && (state&4u)==0u && !solid_hover;
    let role = joint_role_color(interaction.x);
    let review=checking_design() && (state&8u)!=0u && !wireframe;
    let focused=review && (state&1u)!=0u;
    let pointed=review && (state&2u)!=0u;
    var edge_color=color;
    if review {edge_color=select(camera.edge_hovered,camera.edge_selected,focused);}
    else if outside || (focusing_constraint() && (state&8u)==0u) {edge_color=camera.edge_muted;}
    else if (state&4u)==0u && (state&8u)==0u {edge_color=camera.edge_inactive;}
    else if (state&32u)!=0u {edge_color=vec4<f32>(220.0/255.0,91.0/255.0,76.0/255.0,1.0);}
    else if solid_hover {edge_color=camera.edge_hovered;}
    else if (state&16u)!=0u {edge_color=vec4<f32>(90.0/255.0,133.0/255.0,176.0/255.0,1.0);}
    else if role.a > 0.0 {edge_color=vec4<f32>(camera.edge_normal.rgb, color.a);}
    else if (state&1u)!=0u {edge_color=camera.edge_selected;}
    else if (state&2u)!=0u {edge_color=select(camera.edge_hovered,camera.edge_selected,(camera.interaction.w&1u)!=0u && (state&8u)==0u);}
    output.color = target_color(select(edge_color, camera.edge_selected, wireframe));
    output.stamp = select(agent_stamp(interaction), -1.0, wireframe);
    output.clip = vec3<f32>(0.0,0.0,1.0);
    output.center = vec3<f32>(0.0);
    output.faces = faces;
    output.lateral = 0.0;
    output.position = vec4<f32>(2.0,2.0,2.0,1.0);
    // -2 marks an original routed path. Only its own explicit selection or
    // direct hover can reveal it; selecting the containing object cannot.
    if width == -2.0 && (slot_state(interaction.y)&1u)==0u && camera.interaction.x!=interaction.y {return output;}
    if hidden_part(state) || ((state&64u)!=0u && (camera.interaction.w&4u)==0u) {return output;}
    let factors=preview_factors(state);
    let transformed_a=preview_point(world_a,state,interaction.x);
    // 2 marks a line between facets of a curve, which can be picked by itself.
    let picked_line = silhouette_only == 2u && ((slot_state(interaction.y)&1u)!=0u || camera.interaction.x==interaction.y);
    let n0 = preview_vector(normal0 / factors, state);
    let n1 = preview_vector(normal1 / factors, state);
    let n2 = preview_vector(normal2 / factors, state);
    let n3 = preview_vector(normal3 / factors, state);
    var profile = false;
    if silhouette_only != 0u || (camera.viewport.w > 0.0 && width >= 0.0) {
        let toward_eye = view_toward_eye(transformed_a);
        let first_front = dot(n0, toward_eye) > 0.0;
        let silhouette = faces.y == 0u || first_front != (dot(n1, toward_eye) > 0.0)
            || (faces.z != 0u && first_front != (dot(n2, toward_eye) > 0.0))
            || (faces.w != 0u && first_front != (dot(n3, toward_eye) > 0.0));
        if silhouette_only != 0u && !picked_line && (faces.x == 0u || !silhouette) { return output; }
        profile = silhouette && camera.viewport.w > 0.0;
    }
    // Profiles, annotations and hidden selection strokes are independent of Edges.
    if width>=0.0 && camera.interaction.z==0u && camera.interaction.y==0u && !stroke_active && !profile {return output;}
    var a = camera.matrix * vec4<f32>(transformed_a,1.0);
    var b = camera.matrix * vec4<f32>(preview_point(world_b,state,interaction.x),1.0);
    // Linear dimension ticks stay the same size in logical pixels at any
    // zoom. Match linear_dimension_label and depth-test at the anchor.
    if width == -1.5 {
        if a.z < 0.0 || b.z < 0.0 { return output; }
        let delta = (b.xy/b.w - a.xy/a.w) * camera.viewport.xy * vec2<f32>(0.5,-0.5);
        if dot(delta,delta) < 0.000001 { return output; }
        let dir = normalize(delta);
        let tick = (dir * 3.0 + vec2<f32>(-dir.y,dir.x) * 4.0)
            * vec2<f32>(2.0,-2.0) * a.w / camera.viewport.xy;
        b = a + vec4<f32>(tick, 0.0, 0.0);
        a = a - vec4<f32>(tick, 0.0, 0.0);
    }
    if a.z < 0.0 && b.z < 0.0 { return output; }
    if a.z < 0.0 { a = mix(a,b,a.z/(a.z-b.z)); }
    if b.z < 0.0 { b = mix(b,a,b.z/(b.z-a.z)); }
    let screen_delta = (b.xy/b.w - a.xy/a.w) * camera.viewport.xy * vec2<f32>(0.5,-0.5);
    if dot(screen_delta,screen_delta) < 0.01 { return output; }
    let normal = normalize(vec2<f32>(-screen_delta.y,screen_delta.x));
    let fringe = (abs(normal.x) + abs(normal.y)) / camera.viewport.z;
    let profile_width = select(abs(width), camera.viewport.w, profile && !stroke_active);
    let normal_width = select(profile_width, 1.1, role.a > 0.0 && width >= 0.0);
    let base_width=select(select(normal_width,max(3.0,normal_width + 1.0),stroke_active),1.0,outside && !wireframe);
    let stroke_width=select(base_width,select(select(2.25,3.0,pointed),3.5,focused),review);
    let radius = (stroke_width + fringe) * 0.5;
    let offsets = array<vec2<f32>,12>(
        vec2<f32>(0.0,1.0),vec2<f32>(0.0,0.0),vec2<f32>(1.0,1.0),
        vec2<f32>(1.0,1.0),vec2<f32>(0.0,0.0),vec2<f32>(1.0,0.0),
        vec2<f32>(0.0,0.0),vec2<f32>(0.0,-1.0),vec2<f32>(1.0,0.0),
        vec2<f32>(1.0,0.0),vec2<f32>(0.0,-1.0),vec2<f32>(1.0,-1.0));
    let selector = offsets[vertex];
    var clip = a;
    if selector.x > 0.5 { clip = b; }
    // WebGL2 cannot use linear (noperspective) interpolation. Carry clip-space
    // coordinates and cancel perspective interpolation in hidden_center instead.
    output.center = clip.xyz;
    let offset = normal * radius * selector.y * vec2<f32>(2.0,-2.0) / camera.viewport.xy;
    let first = face_depth_offset(transformed_a,n0,preview_vector(inward0*factors,state),clip,offset,faces.x);
    let second = face_depth_offset(transformed_a,n1,preview_vector(inward1*factors,state),clip,offset,faces.y);
    let third = face_depth_offset(transformed_a,n2,preview_vector(inward2*factors,state),clip,offset,faces.z);
    let fourth = face_depth_offset(transformed_a,n3,preview_vector(inward3*factors,state),clip,offset,faces.w);
    // Keep each half of the stroke at least as near as the centerline.
    // Receding incident planes can otherwise push ink behind visible geometry.
    let depth_offset = min(min(first, second), min(third, fourth));
    let depth = clamp(clip.z/clip.w + depth_offset,0.0,1.0);
    let biased = bitcast<f32>(bitcast<u32>(depth) - min(1u,bitcast<u32>(depth)));
    output.position = vec4<f32>(clip.xy + offset * clip.w,biased * clip.w,clip.w);
    if review && !focused && !pointed {
        // Center review dashes and cancel perspective interpolation in coverage.
        output.review_dash = vec2<f32>((selector.x - 0.5) * length(screen_delta) * clip.w, 1.0);
    }
    output.lateral = selector.y;
    output.clip = output.position.xyw;
    return output;
}
fn coverage(input: Output) -> f32 {
    let gradient = max(fwidth(input.lateral),0.0001);
    let peak = min(1.0,2.0/gradient-1.0);
    let amount = clamp((1.0-abs(input.lateral))/gradient,0.0,peak);
    if input.review_dash.y > 0.0 {
        let distance = abs(fract(input.review_dash.x * input.position.w / 14.0 + 0.5) - 0.5) * 14.0;
        return amount * (1.0 - smoothstep(3.0, 4.0, distance));
    }
    return amount;
}
@fragment
fn fragment_main(input: Output) -> @location(0) vec4<f32> {
    let amount = coverage(input);
    if amount < 0.001 { discard; }
    return agent_color(input.color, input.stamp, input.clip) * amount;
}
// A steep incident plane must not pull a hidden edge through another object.
// Test the unexpanded centerline as well as the stroke footprint. Incident-face
// IDs avoid falsely clipping a visible boundary against its own pixel sample.
fn hidden_center(input: Output, paper: bool) -> bool {
    // Fragment position.w is reciprocal clip w. Multiplying the perspective-
    // interpolated center by it recovers screen-linear centerline NDC.
    let center = input.center * input.position.w;
    let size = vec2<i32>(textureDimensions(visible_faces));
    let uv = center.xy * vec2<f32>(0.5,-0.5) + vec2<f32>(0.5);
    let sample_point = uv * vec2<f32>(size);
    let pixel = clamp(vec2<i32>(sample_point),vec2<i32>(0),size-vec2<i32>(1));
    let visible = textureLoad(visible_faces,pixel,0);
    let face = visible.x;
    if face == 0u || any(input.faces == vec4<u32>(face)) { return false; }
    var depth = bitcast<f32>(visible.y);
    if paper {
        // Reconstruct the face depth at the subpixel centerline. A flush
        // joint has equal depth here even when the sampled pixel lies on
        // the portion of the adjacent board that slopes toward the eye.
        let displacement = sample_point - (vec2<f32>(pixel) + vec2<f32>(0.5));
        depth += dot(bitcast<vec2<f32>>(visible.zw), displacement);
    }
    return depth < center.z - 0.00000024;
}
@fragment
fn fragment_visibility(@builtin(position) position: vec4<f32>,
    @location(3) @interpolate(flat) faces: vec4<u32>) -> @location(0) vec2<u32> {
    return vec2<u32>(faces.x,bitcast<u32>(position.z));
}
@fragment
fn fragment_visibility_effect(@builtin(position) position: vec4<f32>,
    @location(3) @interpolate(flat) faces: vec4<u32>,
    @location(7) @interpolate(flat) stamp: f32,
    @location(8) clip: vec3<f32>) -> @location(0) vec2<u32> {
    if agent_reveal(stamp, camera.agent_effect.x, agent_uv(clip), camera.viewport.xy) < 0.0 { discard; }
    return vec2<u32>(faces.x,bitcast<u32>(position.z));
}
@fragment
fn paper_visibility(@builtin(position) position: vec4<f32>,
    @location(3) @interpolate(flat) faces: vec4<u32>,
    @location(7) @interpolate(flat) stamp: f32,
    @location(8) clip: vec3<f32>) -> @location(0) vec4<u32> {
    let slope = vec2<f32>(dpdx(position.z), dpdy(position.z));
    if agent_reveal(stamp, camera.agent_effect.x, agent_uv(clip), camera.viewport.xy) < 0.0 { discard; }
    return vec4<u32>(faces.x,bitcast<u32>(position.z),bitcast<vec2<u32>>(slope));
}
@fragment
fn edge_color(input: Output) -> @location(0) vec4<f32> {
    let amount = coverage(input);
    if amount < 0.001 || hidden_center(input, camera.flags.z != 0.0) { discard; }
    return agent_color(input.color, input.stamp, input.clip) * amount;
}
@fragment
fn edge_depth(input: Output) -> @location(0) vec4<f32> {
    let amount = coverage(input);
    if input.position.z <= 0.0 || input.position.z >= 1.0 || input.color.a < 1.0 || amount < 0.001 || hidden_center(input, camera.flags.z != 0.0) { discard; }
    if agent_reveal(input.stamp, camera.agent_effect.x, agent_uv(input.clip), camera.viewport.xy) < 0.0 { discard; }
    return vec4<f32>(0.0);
}

// Endpoint handles reuse cached vertices and their incident edge slots.
// Shared vertices no longer allocate or draw one circle for every selected end.
@vertex
fn marker_vertex(@location(0) point: vec3<f32>, @location(1) edges: vec4<u32>,
    @builtin(vertex_index) vertex: u32) -> Output {
    var output: Output;
    output.position = vec4<f32>(2.0,2.0,2.0,1.0);
    output.stamp = -2.0;
    output.clip = vec3<f32>(0.0,0.0,1.0);
    var selected = false;
    for(var i=0u;i<4u;i++) {
        let own = slot_state(edges[i]);
        if (own&1u)!=0u && ((own&64u)==0u || (camera.interaction.w&4u)!=0u) {selected=true;break;}
    }
    if !selected {return output;}
    let clip = camera.matrix * vec4<f32>(preview_point(point,1u,0u),1.0);
    if clip.w<=0.0 || clip.z<0.0 || clip.z>clip.w {return output;}
    let corners = array<vec2<f32>,6>(vec2<f32>(-1.0,-1.0),vec2<f32>(1.0,-1.0),vec2<f32>(-1.0,1.0),
        vec2<f32>(-1.0,1.0),vec2<f32>(1.0,-1.0),vec2<f32>(1.0,1.0));
    let offset = corners[vertex] * (3.65 + 1.0/camera.viewport.z);
    output.position = vec4<f32>(clip.xy + offset * vec2<f32>(2.0,-2.0)/camera.viewport.xy * clip.w,0.0,clip.w);
    output.center = vec3<f32>(offset,0.0);
    return output;
}
@fragment
fn marker_color(input: Output) -> @location(0) vec4<f32> {
    let radius = length(input.center.xy);
    let aa = max(fwidth(radius),0.0001);
    let coverage = 1.0-smoothstep(3.65-aa*0.5,3.65+aa*0.5,radius);
    if coverage<=0.001 {discard;}
    let stroke = smoothstep(2.35-aa*0.5,2.35+aa*0.5,radius);
    return target_color(mix(camera.marker_fill,camera.edge_selected,stroke)) * coverage;
}
