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

// Procedural knots, after Larsson et al., "Procedural Texturing of Solid Wood
// with Knots" (SIGGRAPH 2022, MIT, github.com/marialarsson/procedural_knots).
// Every point gets a growth "time" t. Annual rings are isocontours of t. The
// stem has t_s = distance to the pith; each knot has its own cone-shaped time
// field T_b, and the fields are merged with a smooth minimum so the rings
// bend around and flow into the knot. The x axis is the trunk axis (as in the
// ring code below). Knots come from a hash of (cell along x, slot), so the
// shader needs no maps and no uniforms. Distances are in KNOT_UNIT so the
// paper's constants carry over unchanged.
const KNOT_UNIT: f32 = 0.12;   // metres per paper unit (~ trunk radius); tune
const KNOT_SEED: u32 = 17u;    // should become a per-part seed

// How a species branches.
struct Knots {
    pitch: f32,    // metres along x per knot cell
    slots: u32,    // candidate branches per cell
    skip: f32,     // share of the candidates that are missing
    whorl: f32,    // 0 = scattered along the cell, 1 = all at one height, spread around the stem
    tilt: f32,     // branch rise along x per metre of radius
    size: vec2<f32>,  // smallest and largest thickness; 1 is about 20 mm across, 90 mm from the pith
    death: vec2<f32>, // range of the radius (KNOT_UNIT) where a branch died
    dark: f32,     // darkness of the knot
}
fn species_knots(id: u32) -> Knots {
    switch id {
        // Scots pine: about 2 knots per stem diameter of length, in regular whorls (counted on the
        // whorled log of Fig. 17 of the knot paper).
        case 3u: { return Knots(0.40, 4u, 0.15, 1.0, 0.3, vec2<f32>(0.6, 1.05), vec2<f32>(0.3, 1.6), 0.24); }
        // Norway spruce: from a CT-scanned 4 m log (Gran_1 in the paper's repository): 27 knots per
        // metre between and in the whorls, 6 mm across (90th percentile 10 mm) 90 mm from the pith.
        case 4u: { return Knots(0.15, 4u, 0.0, 0.0, 0.17, vec2<f32>(0.18, 0.5), vec2<f32>(0.4, 1.2), 0.2); }
        // Hardwoods and ginkgo: furniture timber is nearly clear.
        case 5u, 6u, 7u, 8u, 9u, 10u, 11u, 12u, 13u, 16u, 17u, 18u, 19u, 20u, 21u: { return Knots(0.45, 1u, 0.75, 0.0, 0.3, vec2<f32>(0.5, 0.9), vec2<f32>(0.3, 1.6), 0.3); }
        default: { return Knots(0.45, 2u, 0.35, 0.0, 0.3, vec2<f32>(1.0), vec2<f32>(0.3, 1.6), 0.3); }
    }
}

fn knot_hash(n: u32) -> u32 {
    var h = n * 747796405u + 2891336453u;
    h = ((h >> ((h >> 28u) + 4u)) ^ h) * 277803737u;
    return (h >> 22u) ^ h;
}
fn knot_rand(cell: i32, slot: u32, salt: u32) -> f32 {
    let h = knot_hash((bitcast<u32>(cell) * 2654435761u) ^ knot_hash(slot * 64u + salt + KNOT_SEED * 4096u));
    return f32(h) * (1.0 / 4294967296.0);
}
// Paper Eq. 2: power smooth minimum of two times.
// Same value as (a^-k + b^-k)^(-1/k), written so that large k or large times
// cannot overflow f32 (the textbook a^k * b^k form turns into inf/NaN).
fn knot_smooth_min(a: f32, b: f32, k: f32) -> f32 {
    let lo = max(min(a, b), 1e-6);
    let hi = max(max(a, b), lo);
    return lo * pow(1.0 + pow(lo / hi, k), -1.0 / k);
}

struct WoodField {
    t: f32,       // growth time in metres; equals the pith distance away from knots
    shade: f32,   // 1 = clear wood, <1 = knot / dead-knot outline
    weight: f32,  // 0..1 knot influence; ring detail is denser where it is high
}

fn wood_field(p: vec3<f32>, center: vec2<f32>, kn: Knots) -> WoodField {
    let rel = p.yz - center;
    let d_m = length(rel);
    let ts = d_m / KNOT_UNIT;                      // Eq. 1 with a constant growth rate
    let range0 = 0.1 + ts * 0.8;                   // knot influence range, faded out
    let range1 = 0.2 + ts * 1.0;
    var min_t = 9.0;
    var inv_sq = 0.0;
    var delta_sum = 0.0;
    var dead_core = 0.0;
    var outline = 1.0;
    var weight = 0.0;
    let c0 = i32(floor((p.x - kn.tilt * d_m) / kn.pitch));
    for (var c = c0 - 1; c <= c0 + 1; c++) {
        for (var s = 0u; s < kn.slots; s++) {
            if knot_rand(c, s, 0u) < kn.skip { continue; }
            // A whorl shares one height (within 30 mm) and spreads its branches around the stem.
            let turn = mix(knot_rand(c, s, 2u), knot_rand(c, 0u, 2u) + (f32(s) + 0.6 * knot_rand(c, s, 7u)) / f32(kn.slots), kn.whorl);
            let start = mix(knot_rand(c, s, 1u), 0.35 + 0.3 * knot_rand(c, 0u, 1u) + 0.03 / kn.pitch * knot_rand(c, s, 8u), kn.whorl);
            let omega = 6.2831853 * turn;
            let dir = vec2<f32>(cos(omega), sin(omega));
            // Pseudo-nearest point on the branch skeleton at the same pith distance.
            let sb = vec3<f32>((f32(c) + start) * kn.pitch + kn.tilt * d_m,
                center + dir * d_m);
            let v = p - sb;
            let db = length(v) / KNOT_UNIT;
            if db >= range1 { continue; }
            // Angle around the branch axis drives a periodic wobble of its radius.
            let beta = atan2(v.x, dot(v.yz, vec2<f32>(-dir.y, dir.x)));
            let ph = 6.2831853 * vec3<f32>(knot_rand(c, s, 3u), knot_rand(c, s, 4u), knot_rand(c, s, 5u));
            let wobble = 0.5 * sin(beta + ph.x + 3.0 * ts) + 0.3 * sin(2.0 * beta + ph.y + 5.0 * ts)
                + 0.2 * sin(5.0 * beta + ph.z + 7.0 * ts);
            let rb = max(0.2 - 0.1 * sqrt(ts) + 0.03 * wobble, 0.04) * mix(kn.size.x, kn.size.y, knot_rand(c, s, 9u));
            var tb = db / rb;
            if db > range0 { tb = mix(tb, 9.0, (db - range0) / (range1 - range0)); }

            // Eq. 2-3: adaptive smoothness, merged time and its smoothing amount.
            let dt = ts - tb;
            let k = 1.75 * dt / (0.3 + abs(dt)) + 3.25;
            let t_i = knot_smooth_min(ts, tb, k);
            var delta = t_i - min(ts, tb);
            // Section 4.2.2: a dead branch stops growing and its smoothing inverts.
            let death = mix(kn.death.x, kn.death.y, knot_rand(c, s, 6u));
            if t_i > death {
                let after = abs(ts - death);
                tb += after;
                let d2 = knot_smooth_min(ts, tb, k + 5.0 * after) - min(ts, tb);
                let td2 = 8.0 * after - 1.0;
                delta = (0.35 - 0.85 * td2 / (0.3 + abs(td2))) * d2;
            }
            if db > range0 { delta *= 1.0 - (db - range0) / (range1 - range0); }
            if tb < death {
                if ts > death { dead_core = max(dead_core, ts - death); }
                if abs(death - t_i) < 0.02 + 0.008 * sin(3.0 * beta + ph.y) { outline = 0.65; }
            }
            min_t = min(min_t, tb);
            inv_sq += 1.0 / max(tb * tb, 1e-6);
            delta_sum += delta;
            weight = max(weight, 1.0 - smoothstep(0.0, range1, db));
        }
    }
    // A knot must not disturb the inside of another knot (Eq. 6).
    let t_b_min = select(9.0, inverseSqrt(inv_sq), inv_sq > 0.0);
    let inside = smoothstep(0.0, 1.0, max(ts - t_b_min, 0.0) / max(ts, 1e-4));
    let t = min(ts, min_t) + delta_sum * (1.0 - inside);
    // Section 4.3: darken inside the knot; dead knots a little more, with an outline.
    let g = 1.0 / pow(clamp(1.2 * t_b_min - ts, 0.001, 1.0) + 1.0, 14.0);
    let shade = (1.0 - g * kn.dark * (1.0 + clamp(3.0 * dead_core, 0.0, 0.5))) * outline;
    return WoodField(t * KNOT_UNIT, shade, weight);
}

// Species woods (0 = the generic procedural wood above and below; the id rides in the low
// nibble of finish.z and the lowest bit of finish.y, see `Wood::species` in
// surface_appearance.rs). Measured on cubes of the Mokume dataset (Larsson et al., SIGGRAPH
// 2025, MIT; sugi SG01, hinoki H01, the others on all 10 cubes of each), which are 4.0 cm
// wide. What the photographs show, and the model follows: the ring width falls from the pith to the bark
// (inner -> outer, relaxing with `falloff`), colour hardly varies across a ring except for
// a thin dark line at the ring boundary, and the colour drifts with the radius: the
// heartwood is a little darker, the outermost sapwood pale.
struct Species {
    inner: f32,    // ring width at the pith (metres)
    outer: f32,    // ring width far from the pith
    falloff: f32,  // radius over which the width settles to `outer`
    line: f32,     // darkness of the thin line at each ring boundary
    heart: f32,    // darkening of the heartwood band
    sap: f32,      // lightening of the outermost sapwood
    sap_radius: f32, // radius where the sapwood begins
    band: f32,     // half width of the dark band at each ring boundary (fraction of a ring)
    warm: f32,     // how much the dark band turns orange (0 none, 1 as measured on pine)
    end: f32,      // brightness of end grain relative to the long faces (sRGB values)
    pore: vec3<f32>, // vessels: darkness, spacing and radius (metres)
    ring_porous: f32, // 1 = vessels only in the earlywood
    fleck: f32,    // darkness of the ray flecks
}
const NO_PORES: vec3<f32> = vec3<f32>(0.0, 0.001, 0.0001);
fn hardwood(width: f32, line: f32, end: f32, pore: vec3<f32>, ring_porous: f32, fleck: f32) -> Species {
    return Species(width, width, 1.0, line, 0.0, 0.0, 1.0, 0.04, 0.0, end, pore, ring_porous, fleck);
}
fn species_params(id: u32) -> Species {
    switch id {
        case 1u: { return Species(0.0096, 0.0056, 0.04, 0.28, 0.09, 0.12, 0.085, 0.04, 0.0, 0.86, NO_PORES, 0.0, 0.0); }   // sugi
        case 2u: { return Species(0.0032, 0.0021, 0.032, 0.20, 0.07, 0.10, 0.085, 0.04, 0.0, 0.90, NO_PORES, 0.0, 0.0); } // hinoki
        // Scots pine: measured on a CC0 600 dpi scan of a 14 cm Dalarna wall log (about 2000
        // rings): 1.0-1.2 mm rings, a broad latewood band (about 25% of a ring, 0.75 x the
        // ring mean at the boundary, turning orange), heartwood darker, outer sapwood paler.
        case 3u: { return Species(0.0012, 0.0010, 0.04, 0.30, 0.10, 0.10, 0.060, 0.14, 1.0, 0.885, NO_PORES, 0.0, 0.0); }
        // Norway spruce: PROVISIONAL, not measured. Pale, creamy, with finer rings and a modest
        // latewood band; no heartwood colour. Replace with numbers from real spruce photos.
        case 4u: { return Species(0.0020, 0.0012, 0.05, 0.16, 0.0, 0.04, 0.070, 0.10, 0.5, 0.885, NO_PORES, 0.0, 0.0); }
        case 5u: { return hardwood(0.0035, 0.06, 0.87, vec3<f32>(0.55, 0.00045, 0.0001), 0.0, 0.0); } // black walnut
        case 6u: { return hardwood(0.0039, 0.08, 0.86, vec3<f32>(0.15, 0.0004, 0.00006), 0.0, 0.0); }  // cherry
        case 7u: { return hardwood(0.0029, 0.17, 0.845, NO_PORES, 0.0, 0.0); }                          // maple
        case 8u: { return hardwood(0.0023, 0.05, 0.855, vec3<f32>(0.50, 0.00045, 0.00014), 1.0, 0.0); } // oak (nara, a white oak)
        case 9u: { return hardwood(0.0028, 0.05, 0.81, vec3<f32>(0.50, 0.00045, 0.00014), 1.0, 0.0); } // red oak
        case 10u: { return hardwood(0.0027, 0.16, 0.87, NO_PORES, 0.0, 0.30); }                        // beech
        case 11u: { return hardwood(0.0037, 0.05, 0.894, vec3<f32>(0.50, 0.00045, 0.00014), 1.0, 0.0); } // chestnut (kuri)
        // Ginkgo is no hardwood, but like one here: wide, faint rings and no heartwood drift.
        case 12u: { return hardwood(0.0051, 0.05, 0.953, NO_PORES, 0.0, 0.0); }
        case 13u: { return hardwood(0.0023, 0.05, 0.82, vec3<f32>(0.55, 0.0004, 0.00012), 1.0, 0.0); } // keyaki
        case 16u: { return hardwood(0.0065, 0.14, 0.89, vec3<f32>(0.45, 0.00045, 0.0001), 0.0, 0.0); } // kurumi (Japanese walnut)
        case 17u: { return hardwood(0.0054, 0.10, 0.88, vec3<f32>(0.30, 0.00034, 0.000055), 0.0, 0.0); } // mizume (Japanese cherry birch)
        case 18u: { return hardwood(0.0020, 0.05, 0.87, vec3<f32>(0.50, 0.0004, 0.00011), 1.0, 0.0); } // elm (nire): six cubes near 1.4 mm, four near 5 mm
        case 19u: { return hardwood(0.0055, 0.03, 0.90, NO_PORES, 0.0, 0.17); }                         // platanus
        case 20u: { return hardwood(0.0050, 0.09, 0.88, vec3<f32>(0.20, 0.00025, 0.00004), 0.0, 0.0); } // sakura
        case 21u: { return hardwood(0.0023, 0.04, 0.90, NO_PORES, 0.0, 0.0); }                          // tochinoki
        default: { return Species(0.0097, 0.0097, 1.0, 0.0, 0.0, 0.0, 1.0, 0.04, 0.0, 1.0, NO_PORES, 0.0, 0.0); }
    }
}
// Ring width at the radius r, and the ring phase (radians): the integral of 2 pi / width.
fn species_ring_width(sp: Species, r: f32) -> f32 {
    return sp.outer + (sp.inner - sp.outer) * exp(-r / sp.falloff);
}
fn species_ring_phase(sp: Species, r: f32) -> f32 {
    return 6.2831853 / sp.outer * (r + sp.falloff * log(species_ring_width(sp, r) / sp.inner));
}
// Colour factor of the heartwood / sapwood drift, slightly redder where it is darker.
fn species_tint(sp: Species, r: f32) -> vec3<f32> {
    let heart = smoothstep(0.0, 0.04, r) * (1.0 - smoothstep(sp.sap_radius - 0.02, sp.sap_radius, r));
    let sap = smoothstep(sp.sap_radius - 0.01, sp.sap_radius + 0.02, r);
    let level = 1.0 - sp.heart * heart + sp.sap * sap;
    return vec3<f32>(level + 0.2 * sp.heart * heart, level, level - 0.25 * sp.heart * heart);
}

fn cell_rand(a: i32, b: i32, c: i32) -> f32 {
    return f32(knot_hash(bitcast<u32>(a) ^ knot_hash(bitcast<u32>(b) ^ knot_hash(bitcast<u32>(c) + 977u)))) * (1.0 / 4294967296.0);
}
// Vessels: thin cylinders along the grain, so end grain shows dots and long grain dashes.
// Zero on average, so the board keeps its colour where the detail fades with distance.
fn vessels(p: vec3<f32>, pore: vec3<f32>, pixel: f32) -> f32 {
    let q = p.yz / pore.y;
    let cell = vec2<i32>(floor(q));
    let x = p.x / 0.004 + cell_rand(cell.x, cell.y, 0);
    let piece = i32(floor(x));
    let middle = vec2<f32>(0.3) + 0.4 * vec2<f32>(cell_rand(cell.x, cell.y, piece * 2 + 1), cell_rand(cell.y, cell.x, piece * 2 + 2));
    let off = length(fract(q) - middle) * pore.y;
    let inside = (1.0 - smoothstep(0.6 * pore.z, 1.2 * pore.z, off)) * (1.0 - smoothstep(0.38, 0.45, abs(fract(x) - 0.5)));
    // Four cells in ten are empty, the others differ in darkness (0.75 on average).
    let lot = cell_rand(cell.x + 7, cell.y, piece);
    let strength = select(0.0, 0.5 + 0.5 * fract(lot * 97.0), lot > 0.4);
    let covered = 0.95 * pore.z * pore.z / (pore.y * pore.y);
    return pore.x * (covered - inside * strength) * (1.0 - smoothstep(pore.z, 4.0 * pore.z, pixel));
}
// Ray flecks: thin radial plates (`plates` of them around the pith), short along the grain.
fn ray_flecks(rel: vec2<f32>, x: f32, pixel: f32, plates: f32) -> f32 {
    let r = length(rel);
    let turn = atan2(rel.y, rel.x) * (plates / 6.2831853);
    let plate = i32(floor(turn));
    let along = x / 0.0045 + cell_rand(plate, 1, 5);
    let out = r / 0.008 + cell_rand(plate, 2, 5);
    if cell_rand(plate, i32(floor(along)), i32(floor(out))) < 0.4 { return 0.0; }
    let gap = r * (6.2831853 / plates);
    let off = abs(fract(turn) - 0.5) * gap;
    let inside = (1.0 - smoothstep(0.0001, 0.0002, off)) * (1.0 - smoothstep(0.2, 0.32, abs(fract(along) - 0.5)));
    // Near the pith the plates would run together.
    return -inside * smoothstep(0.0003, 0.0006, gap) * (1.0 - smoothstep(0.0002, 0.0008, pixel));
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
    let center = -vec2<f32>(0.035 + bend, 0.082);
    var field = WoodField(length(p.yz - center), 1.0, 0.0);
    let species = (u32(round(finish.z * 255.0)) & 15u) | ((u32(round(finish.y * 255.0)) & 1u) << 4u);
    if finish.x > 0.0 { field = wood_field(p, center, species_knots(species)); }
    let radius = field.t;
    let sp = species_params(species);
    var phase = radius * 650.0 + 0.8 * sin(radius * 83.0);
    var ring_frequency = 650.0;
    if species != 0u {
        phase = species_ring_phase(sp, radius) + 0.35 * sin(radius * 83.0);
        ring_frequency = 6.2831853 / species_ring_width(sp, radius);
    }
    let ring = sin(phase);
    var latewood = smoothstep(0.33, 0.96, ring);
    var late_profile = 0.0;
    var detail = 0.0;
    var end_light = 1.0;
    if species != 0u {
        // The dark band is centred on the ring boundary, where the phase is a multiple of 2 pi.
        let across = abs(fract(phase / 6.2831853 + 0.5) - 0.5);
        late_profile = 1.0 - smoothstep(0.0, sp.band, across);
        latewood = late_profile * sp.line / 0.15;
        let pixel = max(footprint.y, footprint.z);
        if sp.pore.x > 0.0 && field.weight < 1.0 {
            // Ring-porous woods have their vessels in the first third of each ring.
            let early = 1.0 - smoothstep(0.3, 0.45, fract(phase / 6.2831853));
            detail = vessels(p, sp.pore, pixel) * mix(1.0, 0.12 + 0.88 * early, sp.ring_porous);
        }
        // On end grain the position along the grain does not change across the screen (within the
        // rounding of a coordinate that can be 100 m from the origin).
        let long_grain = smoothstep(0.1, 0.3, max(footprint.x - 0.00001, 0.0) / max(pixel, 0.000001));
        end_light = mix(sp.end, 1.0, long_grain);
        if sp.fleck > 0.0 {
            // Rays are dark flecks on long grain and pale lines on end grain; platanus has many.
            let plates = select(160.0, 640.0, species == 19u);
            detail += sp.fleck * mix(-0.4, 1.0, long_grain) * ray_flecks(p.yz - center, p.x, pixel, plates);
        }
    }
    let pores = sin(phase * 3.0 + 0.62 * sin(p.x * 79.0 + p.y * 113.0));
    // Rings are up to ~5x denser near a knot, so widen the footprint there.
    let grain_px = dot(footprint, vec3<f32>(170.0, ring_frequency, ring_frequency)) * (1.0 + 4.0 * field.weight);
    // Annual rings: ~100 over a 126 mm radius (1.26 mm each, slightly uneven).
    // They are far too fine to see from a distance, so the coarse ring bands
    // above carry the look and the fine rings fade in only when zoomed in.
    let fine_phase = radius * 5000.0 + 0.5 * sin(radius * 1900.0) + 2.0 * sin(radius * 141.0);
    let fine_late = smoothstep(0.33, 0.96, sin(fine_phase));
    let fine_px = grain_px * 9.5;
    // A species wood has its real rings only: no second, finer ring system.
    let fine_amount = select(0.0, 1.0, species == 0u);
    // Species with a broad latewood band have a paler earlywood plateau between the bands.
    let ring_offset = select(sp.line * 0.2 * smoothstep(0.04, 0.1, sp.band), 0.052, species == 0u);
    let grain = (ring_offset - 0.15 * latewood) * (1.0 - smoothstep(0.38, 2.5, grain_px))
        + fine_amount * (0.02 - 0.07 * fine_late) * (1.0 - smoothstep(0.38, 2.5, fine_px))
        + pores * 0.023 * (1.0 - smoothstep(0.17, 0.8, grain_px));
    // Coarser sanding leaves deeper, wider traces. Fade detail once it is
    // smaller than a pixel so it does not shimmer while the camera moves.
    // finish.z carries the sanding frequency in its high nibble and the species in its low one.
    let frequency = mix(315.0, 2650.0, f32(u32(round(finish.z * 255.0)) >> 4u) / 15.0);
    let scratch_axis = p.y + p.z * 0.68 + p.x * 0.045;
    let scratch_phase = scratch_axis * frequency + sin(p.x * 64.0 + p.z * 48.0);
    let scratch_px = dot(footprint, vec3<f32>(0.045, 1.0, 0.68)) * frequency;
    let scratches = (smoothstep(0.74, 1.0, sin(scratch_phase)) - 0.12) * 0.087
        * (1.0 - smoothstep(0.38, 2.0, scratch_px));
    // Paint and varnish films lower finish.x, which also hides the knot shading.
    let warm = mix(vec3<f32>(1.0), vec3<f32>(1.10, 0.99, 0.86), late_profile * sp.warm * (1.0 - smoothstep(0.38, 2.5, grain_px)));
    let tint = select(vec3<f32>(1.0), species_tint(sp, radius) * warm, species != 0u);
    let diffuse = rgb * mix(vec3<f32>(1.0), tint, finish.x) * (1.0 + (grain + detail) * finish.x - scratches * finish.y) * mix(1.0, end_light, finish.x) * mix(1.0, field.shade, finish.x);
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
