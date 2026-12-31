// Shared by the retained world renderer and the clipped/annotation renderer.
// Coordinates are in metres: part space for wood, face-plane space for glue.
// A translucent warning coat is evaluated per fragment, never per object or
// triangle. Keep the original face alpha and let its material remain visible.
fn reference_overflow_color(point: vec3<f32>, low: vec4<f32>, high: vec4<f32>) -> vec4<f32> {
    if low.w == 0.0 { return vec4<f32>(0.0); }
    let tolerance = max((high.xyz - low.xyz) * 0.000001, vec3<f32>(0.0000001));
    if all(point >= low.xyz - tolerance) && all(point <= high.xyz + tolerance) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(vec3<f32>(1.0, 0.12, 0.08) * 0.35, 0.35);
}
fn reference_overflow_tint(color: vec4<f32>, point: vec3<f32>, low: vec4<f32>, high: vec4<f32>, linear_target: bool) -> vec4<f32> {
    if low.w == 0.0 { return color; }
    var warning = reference_overflow_color(point, low, high);
    if warning.a == 0.0 { return color; }
    if linear_target {
        warning = vec4<f32>(finish_srgb_to_linear(warning.rgb / max(warning.a, 0.000001)) * warning.a, warning.a);
    }
    return vec4<f32>(color.rgb * (1.0 - warning.a) + warning.rgb * color.a, color.a);
}

fn finish_color(rgb: vec3<f32>, alpha: f32, p: vec3<f32>, finish: vec4<f32>) -> vec3<f32> {
    return finish_color_with_derivatives(rgb, alpha, p, finish, dpdx(p.xy), dpdy(p.xy), fwidth(p));
}

fn finish_color_with_derivatives(rgb: vec3<f32>, alpha: f32, p: vec3<f32>, finish: vec4<f32>,
    dx: vec2<f32>, dy: vec2<f32>, footprint: vec3<f32>) -> vec3<f32> {
    if all(finish == vec4<f32>(0.0)) { return rgb; }
    // Glue marks scale with zoom around fixed surface anchors. Keep a
    // readable minimum size and limit close-up overlap; camera derivatives
    // never rephase the surface coordinates (which would slide the pattern).
    if all(finish.xyz == vec3<f32>(1.0)) {
        // A translucent pale-yellow film preserves the receiving face color
        // and alpha. Both whole-face and contact-patch coatings use this path.
        let coated = mix(rgb, vec3<f32>(1.0, 0.94, 0.62) * alpha, 0.18);
        let det = dx.x * dy.y - dx.y * dy.x;
        if abs(det) < 1e-20 { return coated; }
        let u = vec2<f32>(dy.y, -dx.y) / det;
        let along_axis = normalize(u);
        let across_axis = vec2<f32>(-along_axis.y, along_axis.x);
        let glyph_scale = clamp(length(u) * 0.002, 0.25, 1.25);
        let pitch = vec2<f32>(0.135, 0.066);
        // Match density to the projected face, with room around each glyph.
        // Nested levels add/remove anchors without sliding surviving marks.
        // Allow finer levels when zoomed in as well as coarser levels far away.
        let needed = vec2<f32>(
            64.0 / length(u) + 12.0 * abs(dot(vec2<f32>(dx.x, dy.x), across_axis)),
            36.0 * length(vec2<f32>(dx.y, dy.y)));
        let stride = exp2(ceil(log2(needed / pitch)));
        // Evaluate every anchor whose pixel-sized curve can cover this
        // fragment, rather than clipping the curve to the nearest cell.
        let surface_along = dx * along_axis.x + dy * along_axis.y;
        let surface_across = dx * across_axis.x + dy * across_axis.y;
        let extent = (abs(surface_along) * 24.0 + abs(surface_across) * 6.0) * max(glyph_scale, 1.0);
        let pixel = 1.0 / glyph_scale;
        var outline = 0.0;
        var bead = 0.0;
        var row = ceil((p.y - extent.y) / (pitch.y * stride.y)) * stride.y;
        let last_row = floor((p.y + extent.y) / (pitch.y * stride.y)) * stride.y;
        loop {
            if row > last_row { break; }
            let stagger = fract(row * 0.37);
            var column = ceil(((p.x - extent.x) / pitch.x + stagger) / stride.x) * stride.x;
            let last_column = floor(((p.x + extent.x) / pitch.x + stagger) / stride.x) * stride.x;
            loop {
                if column > last_column { break; }
                let anchor = vec2<f32>((column - stagger) * pitch.x, row * pitch.y);
                let delta = p.xy - anchor;
                let screen = vec2<f32>(dy.y * delta.x - dy.x * delta.y,
                    dx.x * delta.y - dx.y * delta.x) / det;
                let q = vec2<f32>(dot(screen, along_axis), dot(screen, across_axis) * sign(det)) / glyph_scale;
                let x = clamp(q.x, -22.0, 22.0);
                let bend = 4.0 * sin(x * 0.14);
                let slope = 0.56 * cos(x * 0.14);
                let distance = length(vec2<f32>(q.x - x, (q.y - bend) / sqrt(1.0 + slope * slope)));
                outline = max(outline, 1.0 - smoothstep(0.7 * max(pixel, 1.0), 1.6 * max(pixel, 1.0), distance));
                bead = max(bead, 1.0 - smoothstep(0.25 * max(pixel, 1.0), max(pixel, 1.0), distance));
                // Exact early out: further overlaps cannot add coverage.
                if bead == 1.0 { break; }
                column += stride.x;
            }
            if bead == 1.0 { break; }
            row += stride.y;
        }
        // An amber rim keeps pale yellow visible on light wood, while the
        // independent bead color also remains visible on dark painted faces.
        let rimmed = mix(coated, vec3<f32>(0.63, 0.40, 0.06) * alpha, outline * 0.8);
        return mix(rimmed, vec3<f32>(0.98, 0.78, 0.22) * alpha, bead * 0.96);
    }
    // An off-center trunk creates long curved stripes on the sides and
    // growth rings on end grain. The same function continues across edges.
    let bend = 0.007 * sin(p.x * 16.0 + p.z * 13.0) + 0.003 * sin(p.x * 43.0);
    let radius = length(p.yz + vec2<f32>(0.035 + bend, 0.082));
    let phase = radius * 650.0 + 0.8 * sin(radius * 83.0);
    let ring = sin(phase);
    let latewood = smoothstep(0.33, 0.96, ring);
    let pores = sin(phase * 3.0 + 0.62 * sin(p.x * 79.0 + p.y * 113.0));
    let grain_px = dot(footprint, vec3<f32>(170.0, 650.0, 650.0));
    let grain = (0.052 - 0.15 * latewood) * (1.0 - smoothstep(0.38, 2.5, grain_px))
        + pores * 0.023 * (1.0 - smoothstep(0.17, 0.8, grain_px));
    // Coarser sanding leaves deeper, wider traces. Fade detail once it is
    // smaller than a pixel so it does not shimmer while the camera moves.
    let frequency = mix(315.0, 2650.0, finish.z);
    let scratch_axis = p.y + p.z * 0.68 + p.x * 0.045;
    let scratch_phase = scratch_axis * frequency + sin(p.x * 64.0 + p.z * 48.0);
    let scratch_px = dot(footprint, vec3<f32>(0.045, 1.0, 0.68)) * frequency;
    let scratches = (smoothstep(0.74, 1.0, sin(scratch_phase)) - 0.12) * 0.087
        * (1.0 - smoothstep(0.38, 2.0, scratch_px));
    let diffuse = rgb * (1.0 + grain * finish.x - scratches * finish.y);
    return min(vec3<f32>(alpha), mix(diffuse, vec3<f32>(alpha), finish.w));
}

fn finish_srgb_to_linear(rgb: vec3<f32>) -> vec3<f32> {
    return select(rgb / 12.92, pow((rgb + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)),
        rgb > vec3<f32>(0.04045));
}

// Match grain_variation's wrapping u64 hash using portable u32 limbs. WebGL
// has no 64-bit integers; keeping the hash exact prevents pattern changes
// between backends, previews, zoom levels and the bounded CPU fallback.
fn grain_mul64(a: vec2<u32>, b: vec2<u32>) -> vec2<u32> {
    let a0 = a.x & 65535u;
    let a1 = a.x >> 16u;
    let b0 = b.x & 65535u;
    let b1 = b.x >> 16u;
    let p0 = a0 * b0;
    let p1 = a0 * b1;
    let p2 = a1 * b0;
    let carry = (p0 >> 16u) + (p1 & 65535u) + (p2 & 65535u);
    return vec2<u32>((p0 & 65535u) | (carry << 16u),
        a.y * b.x + a.x * b.y + a1 * b1 + (p1 >> 16u) + (p2 >> 16u) + (carry >> 16u));
}
fn grain_signed64(value: i32) -> vec2<u32> {
    return vec2<u32>(bitcast<u32>(value), select(0u, 4294967295u, value < 0));
}
fn grain_variation(column: i32, row: i32) -> f32 {
    let key = grain_mul64(grain_signed64(column), vec2<u32>(0x7f4a7c15u, 0x9e3779b9u)) ^
        grain_mul64(grain_signed64(row), vec2<u32>(0x1ce4e5b9u, 0xbf58476du));
    let shifted = vec2<u32>((key.x >> 30u) | (key.y << 2u), key.y >> 30u);
    let mixed = grain_mul64(key ^ shifted, vec2<u32>(0x133111ebu, 0x94d049bbu));
    let upper = (mixed.y ^ (mixed.y >> 31u)) >> 16u;
    return f32(upper) / 32767.5 - 1.0;
}

// Perspective-correct screen displacement from this fragment to a fixed
// surface anchor. Packed coordinates and reciprocal W are affine in pixels.
fn grain_pixel_delta(anchor_uv: vec2<f32>, packed: vec4<f32>, dx: vec4<f32>, dy: vec4<f32>) -> vec2<f32> {
    let x = dx.xy - anchor_uv * dx.w;
    let y = dy.xy - anchor_uv * dy.w;
    let det = x.x * y.y - x.y * y.x;
    let safe_det = select(-1e-25, 1e-25, det >= 0.0);
    let divisor = select(safe_det, det, abs(det) > 1e-25);
    let delta = anchor_uv * packed.w - packed.xy;
    return vec2<f32>(y.y * delta.x - y.x * delta.y, x.x * delta.y - x.y * delta.x) / divisor;
}
fn grain_direction_coverage(packed: vec4<f32>, dx: vec4<f32>, dy: vec4<f32>, width: f32) -> f32 {
    let p = packed.xy / max(packed.w, 1e-20);
    let end_grain = packed.z / max(packed.w, 1e-20) > 0.5;
    let across = select(0.66, 1.0, end_grain);
    let nearest_row = i32(clamp(floor(p.y / across), -1000000.0, 1000000.0));
    var coverage = 0.0;
    for (var r = -1; r <= 1; r++) {
        let row = nearest_row + r;
        var pitch = 1.35;
        var offset = 0.0;
        var y = f32(row) * across;
        if end_grain {
            pitch = 1.0;
        } else if row != 0 {
            pitch += 0.09 * grain_variation(row, 11);
            offset = 0.54 * grain_variation(row, 29);
            y += 0.13 * grain_variation(row, 47);
        }
        let nearest_column = i32(clamp(floor((p.x - offset) / pitch), -1000000.0, 1000000.0));
        for (var c = -1; c <= 1; c++) {
            let column = nearest_column + c;
            var jitter = 0.0;
            if !end_grain && (row != 0 || column != 0) { jitter = 0.06 * grain_variation(column, row); }
            let anchor = vec2<f32>(f32(column) * pitch + offset + jitter, y);
            if end_grain {
                let q = grain_pixel_delta(anchor, packed, dx, dy);
                let rotated = abs(vec2<f32>(0.92387953*q.x + 0.38268343*q.y, -0.38268343*q.x + 0.92387953*q.y));
                let edge = max(max(rotated.x, rotated.y), (rotated.x + rotated.y) * 0.70710678);
                coverage = max(coverage, select(0.0, 1.0, edge <= width * 0.65 * 0.92387953));
            } else {
                let half_length = 0.40 + 0.06 * grain_variation(column + 31, row);
                let a = grain_pixel_delta(anchor - vec2<f32>(half_length, 0.0), packed, dx, dy);
                let b = grain_pixel_delta(anchor + vec2<f32>(half_length, 0.0), packed, dx, dy);
                let length = max(distance(a, b), 1e-8);
                let direction = (b - a) / length;
                let normal = vec2<f32>(-direction.y, direction.x);
                let along = -dot(a, direction);
                let fringe = max(abs(normal.x) + abs(normal.y), 1e-8);
                let amount = clamp(((width + fringe) * 0.5 - abs(dot(a, normal))) / fringe, 0.0, min(1.0, width / fringe));
                coverage = max(coverage, select(0.0, amount, along >= 0.0 && along <= length));
            }
        }
    }
    return coverage;
}

// Shared by the resident scene and by rigidly posed Assembly boards.
fn surface_brightness(n: vec3<f32>, light: vec3<f32>) -> f32 {
    return 0.62 + 0.38 * max(dot(n, light), 0.0);
}

fn finish_highlight(sheen: f32, n: vec3<f32>, eye: vec3<f32>, light: vec3<f32>) -> f32 {
    let half_dir = normalize(normalize(eye) + light);
    return sheen * 0.65 * pow(max(0.0, dot(n, half_dir)), 5.0 + 31.0 * sheen);
}

fn surface_grain_overlay(surface: vec3<f32>, color: vec3<f32>, direction: vec3<f32>, reciprocal_w: f32, pixel_scale: f32) -> vec3<f32> {
    let packed = vec4<f32>(direction, 1.0) * reciprocal_w;
    let dx = dpdx(packed);
    let dy = dpdy(packed);
    if abs(direction.z) <= 0.5 { return surface; }
    let coverage = grain_direction_coverage(packed, dx, dy, 0.85 * pixel_scale);
    let light = dot(color, vec3<f32>(0.3, 0.59, 0.11)) > 0.52;
    let ink = select(vec3<f32>(231.0,197.0,255.0), vec3<f32>(67.0,27.0,143.0), light) / 255.0;
    return mix(surface, ink, coverage);
}
