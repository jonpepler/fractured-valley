// Living figures (WO28): people and animals as bones, each bone a capsule
// (a cone with rounded ends, or a ball) ray-cast in the orthographic iso
// projection at the native resolution, so bodies land on the same pixel
// grid as the cells.
//
// The camera looks along -(1, 1, 1): a cell (x, y, z) has its sprite at
// screen (2(x - y), x + y - 2z), and x + y + z grows toward the camera.
// So the pixel at native (px, py) sees the world line
//   W(s) = (a, b, 0) + s (1, 1, 1),  2(a - b) = px', a + b = py'
// (px', py' relative to the camera origin, less the 2-pixel offset from a
// sprite's corner to its top vertex), and the depth key of a hit is just
// x + y + z of the hit point: the same key as the cells' depth, continuous
// across the body, so cells and bodies hide each other.

// Keep in step with shader.wgsl's Globals.
struct Globals {
    origin: vec2<i32>,
    native_size: vec2<u32>,
    out_size: vec2<u32>,
    scale: u32,
    tick: u32,
    inv_exposure: f32,
    day: f32,
    depth_div: f32,
    encode_srgb: u32,
    outline: vec4<f32>,
    light_curve: f32,
    depth_off: f32,
    _pad1: f32,
    _pad2: f32,
    wind: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: Globals;

// Brightness steps per stop of light (as shader.wgsl's).
const LIGHT_STEPS: f32 = 3.0;

// Light as it shows (as shader.wgsl's `shown`): divided by the exposure,
// through the tone curve, snapped to steps of 1/LIGHT_STEPS of a stop.
fn shown(light: vec3<f32>) -> vec3<f32> {
    let s = pow(max(light * g.inv_exposure, vec3<f32>(0.0)), vec3<f32>(g.light_curve));
    let l = dot(s, vec3<f32>(0.2126, 0.7152, 0.0722));
    if l <= 0.0 { return s; }
    let snapped = exp2(round(log2(l) * LIGHT_STEPS) / LIGHT_STEPS);
    return s * (snapped / l);
}

// One bone. `a`, `b`: its ends (world cells) and radii (w).
struct Bone {
    @location(0) a: vec4<f32>,
    @location(1) b: vec4<f32>,
    // Linear colour; w = flags (see figures.rs).
    @location(2) albedo: vec4<f32>,
    // Second colour (hair, shoes); w = the figure's number + 1.
    @location(3) alt: vec4<f32>,
    // Light around the figure, W/m² per band.
    @location(4) light: vec4<f32>,
    // Facing (xy), and the figure's left (zw).
    @location(5) facing: vec4<f32>,
    // A mark's mark_span: share along the bone from (x) to (y), and how much the
    // surface must face `mark_dir` (z).
    @location(6) mark_span: vec4<f32>,
    @location(7) mark_dir: vec4<f32>,
};

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) a: vec4<f32>,
    @location(1) @interpolate(flat) b: vec4<f32>,
    @location(2) @interpolate(flat) albedo: vec4<f32>,
    @location(3) @interpolate(flat) alt: vec4<f32>,
    @location(4) @interpolate(flat) light: vec4<f32>,
    @location(5) @interpolate(flat) facing: vec4<f32>,
    @location(6) @interpolate(flat) mark_span: vec4<f32>,
    @location(7) @interpolate(flat) mark_dir: vec4<f32>,
};

const EYES: u32 = 1u;     // a face with eyes toward `facing` (a person's head)
const HAIR: u32 = 2u;     // hair over the crown and back of the head (alt colour)
const SHOES: u32 = 4u;    // the last stretch toward `b` is a shoe (alt colour)
const SIDE_EYE: u32 = 8u; // an animal's eye on each side near `a`
const LOWER: u32 = 16u;   // trousers: the cloth drawn darker than the shirt
const PATCH: u32 = 32u;   // a mark: only the mark_span is drawn, in `albedo`
// WO30 lab looks (see lib.rs `Look`).
const LOOK_PIXEL: u32 = 64u;
const LOOK_VOXEL: u32 = 128u;
const LOOK_FLAT: u32 = 256u;
const LOOK_SOFT: u32 = 512u;   // B1: soft outline in the figure's own darker shade
const LOOK_NOLINE: u32 = 1024u; // B2, B3: no outline, a lit rim
const LOOK_MIN: u32 = 2048u;    // B3: two tones a colour
const LOOK_BIG: u32 = 4096u;    // B3+: art pixels of 3 × 3

// World point to native pixel (continuous).
fn project(w: vec3<f32>) -> vec2<f32> {
    return vec2<f32>(g.origin) + vec2<f32>(2.0 * (w.x - w.y) + 2.0, w.x + w.y - 2.0 * w.z + 2.0);
}

@vertex
fn vs_bone(@builtin(vertex_index) vi: u32, bone: Bone) -> VOut {
    var corners = array<vec2<f32>, 6>(vec2(0., 0.), vec2(1., 0.), vec2(0., 1.), vec2(1., 0.), vec2(1., 1.), vec2(0., 1.));
    let c = corners[vi];
    // The screen box around both end balls: a ball of radius r shows as an
    // ellipse 2√2·r wide and √6·r tall (half-axes), plus a pixel.
    let pa = project(bone.a.xyz);
    let pb = project(bone.b.xyz);
    // (WO30 lab: two pixels more, for the boxes' corners and half-voxel limbs.)
    let ra = vec2<f32>(2.8285 * bone.a.w, 2.4495 * bone.a.w) + vec2<f32>(3.0);
    let rb = vec2<f32>(2.8285 * bone.b.w, 2.4495 * bone.b.w) + vec2<f32>(3.0);
    let lo = floor(min(pa - ra, pb - rb));
    let hi = ceil(max(pa + ra, pb + rb));
    let px = mix(lo, hi, c);
    let size = vec2<f32>(g.native_size);
    var out: VOut;
    out.pos = vec4<f32>(px.x / size.x * 2.0 - 1.0, 1.0 - px.y / size.y * 2.0, 0.5, 1.0);
    out.a = bone.a;
    out.b = bone.b;
    out.albedo = bone.albedo;
    out.alt = bone.alt;
    out.light = bone.light;
    out.facing = bone.facing;
    out.mark_span = bone.mark_span;
    out.mark_dir = bone.mark_dir;
    return out;
}

// Nearest hit of a ray (ro, unit rd) with a cone of radii ra, rb between
// pa and pb, rounded by balls at both ends (Quílez's round-cone
// intersection). Returns (distance, normal), distance < 0 for a miss.
fn round_cone(ro: vec3<f32>, rd: vec3<f32>, pa: vec3<f32>, pb: vec3<f32>, ra: f32, rb: f32) -> vec4<f32> {
    let ba = pb - pa;
    let oa = ro - pa;
    let ob = ro - pb;
    let rr = ra - rb;
    let m0 = dot(ba, ba);
    let m1 = dot(ba, oa);
    let m2 = dot(ba, rd);
    let m3 = dot(rd, oa);
    let m5 = dot(oa, oa);
    let m6 = dot(ob, rd);
    let m7 = dot(ob, ob);
    // The cone's side (only when neither ball swallows the other).
    let d2 = m0 - rr * rr;
    if d2 > 1e-6 {
        let k2 = d2 - m2 * m2;
        let k1 = d2 * m3 - m1 * m2 + m2 * rr * ra;
        let k0 = d2 * m5 - m1 * m1 + m1 * rr * ra * 2.0 - m0 * ra * ra;
        let h = k1 * k1 - k0 * k2;
        if h < 0.0 { return vec4<f32>(-1.0); }
        let t = (-sqrt(h) - k1) / k2;
        let y = m1 - ra * rr + t * m2;
        if y > 0.0 && y < d2 {
            return vec4<f32>(t, normalize(d2 * (oa + t * rd) - ba * y));
        }
    }
    // The end balls.
    let h1 = m3 * m3 - m5 + ra * ra;
    let h2 = m6 * m6 - m7 + rb * rb;
    if max(h1, h2) < 0.0 { return vec4<f32>(-1.0); }
    var r = vec4<f32>(1e20, 0.0, 0.0, 1.0);
    if h1 > 0.0 {
        let t = -m3 - sqrt(h1);
        r = vec4<f32>(t, (oa + t * rd) / ra);
    }
    if h2 > 0.0 {
        let t = -m6 - sqrt(h2);
        if t < r.x { r = vec4<f32>(t, (ob + t * rd) / rb); }
    }
    return r;
}


// Signed distance to a round cone (Quílez), radii ra at a, rb at b.
fn sd_round_cone(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, ra: f32, rb: f32) -> f32 {
    let ba = b - a;
    let l2 = dot(ba, ba);
    if l2 < 1e-8 { return length(p - a) - ra; }
    let rr = ra - rb;
    let a2 = l2 - rr * rr;
    let il2 = 1.0 / l2;
    let pa = p - a;
    let y = dot(pa, ba);
    let z = y - l2;
    let xv = pa * l2 - ba * y;
    let x2 = dot(xv, xv);
    let y2 = y * y * l2;
    let z2 = z * z * l2;
    let k = sign(rr) * rr * rr * x2;
    if sign(z) * a2 * z2 > k { return sqrt(x2 + z2) * il2 - rb; }
    if sign(y) * a2 * y2 < k { return sqrt(x2 + y2) * il2 - ra; }
    return (sqrt(x2 * a2 * il2) + y * rr) * il2 - ra;
}

// The smooth outward direction of a bone at p (for marks, hair, eyes).
fn bone_normal(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>) -> vec3<f32> {
    let ba = b - a;
    let l2 = dot(ba, ba);
    let t = select(0.0, clamp(dot(p - a, ba) / l2, 0.0, 1.0), l2 > 1e-8);
    let d = p - (a + ba * t);
    if dot(d, d) < 1e-10 { return vec3<f32>(0.0, 0.0, 1.0); }
    return normalize(d);
}

// A bone's own frame: along it (u), across it level (s), and up (w).
fn bone_frame(a: vec3<f32>, b: vec3<f32>, left: vec3<f32>) -> mat3x3<f32> {
    let ba = b - a;
    var u = vec3<f32>(-left.y, left.x, 0.0);
    if dot(ba, ba) > 1e-6 { u = normalize(ba); }
    var s = cross(vec3<f32>(0.0, 0.0, 1.0), u);
    if dot(s, s) < 1e-4 { s = left; }
    s = normalize(s);
    let w = cross(u, s);
    return mat3x3<f32>(u, s, w);
}

// Distance to a bone drawn as a squared-off box (pixel look): as long as
// the bone plus its end radii, as wide as its radius there, corners
// rounded by a third of it. Local coordinates in `q`.
fn sd_bone_box(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, ra: f32, rb: f32, f: mat3x3<f32>) -> f32 {
    let len = length(b - a);
    let d = p - a;
    let x = dot(d, f[0]);
    let s = clamp(x / max(len, 1e-4), 0.0, 1.0);
    let r = mix(ra, rb, s);
    let q = vec3<f32>(x - 0.5 * len, dot(d, f[1]), dot(d, f[2]));
    let round = 0.3 * r;
    let h = vec3<f32>(0.5 * len + 0.75 * r, r, r) - vec3<f32>(round);
    let e = abs(q) - h;
    return length(max(e, vec3<f32>(0.0))) + min(max(e.x, max(e.y, e.z)), 0.0) - round;
}

// The face of the box at p (pixel look): the box axis the point is
// farthest out along, as a world direction.
fn box_face(p: vec3<f32>, a: vec3<f32>, b: vec3<f32>, ra: f32, rb: f32, f: mat3x3<f32>) -> vec3<f32> {
    let len = length(b - a);
    let d = p - a;
    let x = dot(d, f[0]);
    let s = clamp(x / max(len, 1e-4), 0.0, 1.0);
    let r = mix(ra, rb, s);
    let q = vec3<f32>(x - 0.5 * len, dot(d, f[1]), dot(d, f[2]));
    let e = abs(q) / vec3<f32>(0.5 * len + 0.75 * r, r, r);
    if e.x >= e.y && e.x >= e.z { return f[0] * sign(q.x); }
    if e.y >= e.z { return f[1] * sign(q.y); }
    return f[2] * sign(q.z);
}

// A small hash for per-voxel variation.
fn hash3(v: vec3<i32>) -> f32 {
    var h = u32(v.x) * 73856093u ^ u32(v.y) * 19349663u ^ u32(v.z) * 83492791u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    return f32(h & 1023u) / 1023.0;
}

struct FOut {
    @location(0) colour: vec4<f32>,
    // Which figure (r, its number + 1) and its depth here (g), for outlines.
    @location(1) mask: vec4<f32>,
    // The colour of a soft outline drawn beside this pixel (WO30 lab).
    @location(2) edge: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

// Key light for the figures' own shading, chosen so a top, a +y and a +x
// facing surface shade as the cells' faces do (1, 0.82, 0.66).
const KEY = vec3<f32>(0.205, 0.504, 0.840);

@fragment
fn fs_bone(v: VOut) -> FOut {
    let flags = u32(v.albedo.w + 0.5);
    // The pixel look draws in art pixels of 2 × 2: every pixel of a block
    // sees what the block's centre sees.
    var px = v.pos.xy;
    if (flags & LOOK_BIG) != 0u { px = floor(px / 3.0) * 3.0 + vec2<f32>(1.5); }
    else if (flags & LOOK_PIXEL) != 0u { px = floor(px * 0.5) * 2.0 + vec2<f32>(1.0); }
    // This pixel's centre, relative to the camera, as a world line.
    let s = px - vec2<f32>(g.origin) - vec2<f32>(2.0);
    let w0 = vec3<f32>((s.x * 0.5 + s.y) * 0.5, (s.y - s.x * 0.5) * 0.5, 0.0);
    // Start the ray in front of the bone (larger key) and cast it away from
    // the camera.
    let top = max(dot(v.a.xyz, vec3<f32>(1.0)), dot(v.b.xyz, vec3<f32>(1.0))) + 2.0 * max(v.a.w, v.b.w) + 1.0;
    let ro = w0 + vec3<f32>((top - s.y) / 3.0);
    let rd = -vec3<f32>(0.57735027);
    var p = vec3<f32>(0.0);
    // `n`: the smooth surface direction (marks, hair, eyes); `face`: what
    // the shading sees.
    var n = vec3<f32>(0.0, 0.0, 1.0);
    var face = n;
    var grain = 0.5;
    if (flags & LOOK_VOXEL) != 0u {
        // The voxel edge (cells) rides in mark_dir.w.
        let VOXEL = v.mark_dir.w;
        // Walk the voxels the pixel's line passes through, nearest first
        // (Amanatides & Woo), inside the bone's box; the first whose centre
        // is in the bone (at least half a voxel thick) is hit, on the face
        // the line came in through.
        let rmax = max(v.a.w, v.b.w) + VOXEL;
        let lo = min(v.a.xyz, v.b.xyz) - vec3<f32>(rmax);
        let hi = max(v.a.xyz, v.b.xyz) + vec3<f32>(rmax);
        let t_in3 = (hi - ro) / rd;
        let t_out3 = (lo - ro) / rd;
        let t_in = max(t_in3.x, max(t_in3.y, t_in3.z));
        let t_out = min(t_out3.x, min(t_out3.y, t_out3.z));
        if t_in > t_out { discard; }
        var axis = 0;
        if t_in3.y >= t_in3.x && t_in3.y >= t_in3.z { axis = 1; }
        if t_in3.z >= t_in3.x && t_in3.z >= t_in3.y { axis = 2; }
        let start = ro + rd * (t_in + 1e-4);
        var vox = vec3<i32>(floor(start / VOXEL));
        var t_max = (vec3<f32>(vox) * VOXEL - ro) / rd;
        let t_delta = VOXEL / abs(rd.x);
        var t_enter = t_in;
        var found = false;
        let half = 0.5 * VOXEL;
        for (var k = 0; k < 160; k += 1) {
            let c = (vec3<f32>(vox) + vec3<f32>(0.5)) * VOXEL;
            if sd_round_cone(c, v.a.xyz, v.b.xyz, max(v.a.w, half), max(v.b.w, half)) <= 0.0 {
                found = true;
                n = bone_normal(c, v.a.xyz, v.b.xyz);
                grain = hash3(vox);
                break;
            }
            if t_max.x <= t_max.y && t_max.x <= t_max.z { axis = 0; t_enter = t_max.x; vox.x -= 1; t_max.x += t_delta; }
            else if t_max.y <= t_max.z { axis = 1; t_enter = t_max.y; vox.y -= 1; t_max.y += t_delta; }
            else { axis = 2; t_enter = t_max.z; vox.z -= 1; t_max.z += t_delta; }
            if t_enter > t_out { break; }
        }
        if !found { discard; }
        p = ro + rd * t_enter;
        face = vec3<f32>(0.0);
        face[axis] = 1.0;
    } else {
        let hit = round_cone(ro, rd, v.a.xyz, v.b.xyz, v.a.w, v.b.w);
        if hit.x < 0.0 || hit.x > 1e19 { discard; }
        p = ro + rd * hit.x;
        n = hit.yzw;
        face = n;
    }
    let key = dot(p, vec3<f32>(1.0));

    if (flags & PATCH) != 0u {
        let ba = v.b.xyz - v.a.xyz;
        let along = select(0.5, dot(p - v.a.xyz, ba) / max(dot(ba, ba), 1e-6), dot(ba, ba) > 1e-6);
        let d = v.mark_dir.xyz;
        if along < v.mark_span.x || along > v.mark_span.y { discard; }
        if dot(d, d) > 0.0 && dot(n, d) < v.mark_span.z { discard; }
    }
    var albedo = v.albedo.rgb;
    let f3 = vec3<f32>(v.facing.xy, 0.0);
    let left = vec3<f32>(v.facing.zw, 0.0);
    if (flags & HAIR) != 0u {
        // Hair over the crown and the back of the head, the face bare.
        let toward = dot(n, f3);
        if n.z > 0.55 || toward < -0.25 || (n.z > 0.3 && toward < 0.3) { albedo = v.alt.rgb; }
    }
    if (flags & LOWER) != 0u { albedo = albedo * 0.6; }
    if (flags & SHOES) != 0u {
        let ba = v.b.xyz - v.a.xyz;
        let along = dot(p - v.a.xyz, ba) / max(dot(ba, ba), 1e-6);
        if along > 0.82 { albedo = v.alt.rgb; }
    }
    var col = vec3<f32>(0.0);
    if (flags & LOOK_VOXEL) != 0u {
        // As the cells' faces: top 1, +y 0.82, +x 0.66, with a little grain.
        let tone = select(select(0.66, 0.82, face.y > 0.5), 1.0, face.z > 0.5);
        col = albedo * shown(v.light.rgb) * tone * (0.97 + 0.06 * grain);
    } else if (flags & LOOK_PIXEL) != 0u {
        // Three tones (two in the minimal look), hue-shifted: lit warmer,
        // shade cooler; no gradient.
        let l = dot(n, KEY);
        let lit = shown(v.light.rgb);
        let warm = vec3<f32>(1.06, 1.0, 0.9);
        let cool = vec3<f32>(0.88, 0.95, 1.12);
        if (flags & LOOK_MIN) != 0u {
            col = select(albedo * lit * 0.6 * cool, albedo * lit * 1.0 * warm, l > 0.35);
        } else if l > 0.6 { col = albedo * lit * 1.08 * warm; }
        else if l > 0.2 { col = albedo * lit * 0.8; }
        else { col = albedo * lit * 0.55 * cool; }
        // No outline: the edge that faces the light catches it.
        if (flags & LOOK_NOLINE) != 0u && l > 0.86 { col = albedo * lit * 1.3 * warm; }
    } else if (flags & LOOK_FLAT) != 0u {
        // One tone, and a lit rim toward the light.
        // A silhouette: near black in the body's hue, its colour only on
        // the rim that faces the light (one bit of shading).
        let rim = dot(n, KEY) > 0.8;
        col = select(albedo * 0.1 + vec3<f32>(0.012, 0.01, 0.016), albedo * shown(v.light.rgb) * 1.1, rim);
    } else {
        var shade = 0.55 + 0.536 * dot(n, KEY);
        // Pixel art: shade in a few flat steps.
        shade = max(0.45, round(shade * 4.0) / 4.0);
        col = albedo * shown(v.light.rgb) * shade;
    }
    if (flags & EYES) != 0u {
        let toward = dot(n, f3);
        let across = abs(dot(n, left));
        if toward > 0.4 && n.z > -0.1 && n.z < 0.35 && across > 0.12 && across < 0.65 { col = col * 0.2; }
    }
    if (flags & SIDE_EYE) != 0u {
        let ba = v.b.xyz - v.a.xyz;
        let along = dot(p - v.a.xyz, ba) / max(dot(ba, ba), 1e-6);
        if along < 0.3 && abs(dot(n, left)) > 0.7 && n.z > 0.0 { col = col * 0.25; }
    }
    var out: FOut;
    let depth = clamp((key - g.depth_off) / g.depth_div, 0.0, 1.0);
    out.colour = vec4<f32>(col, 1.0);
    // Outline style for this pixel's figure: 0 thin dark, 1 two-pixel
    // dark, 2 soft (in `edge`), 3 none.
    var style = 0.0;
    if (flags & LOOK_PIXEL) != 0u { style = 1.0; }
    if (flags & LOOK_SOFT) != 0u { style = 2.0; }
    if (flags & LOOK_NOLINE) != 0u { style = 3.0; }
    out.mask = vec4<f32>(v.alt.w, depth, style, 1.0);
    // A soft outline: the figure's mid colour, darker and cooler.
    out.edge = vec4<f32>(albedo * shown(v.light.rgb) * 0.42 * vec3<f32>(0.9, 0.95, 1.1), 1.0);
    out.depth = depth;
    return out;
}

// A soft-edged shadow on the ground under a figure: an ellipse at height
// `a.z`, `a.w` long along the facing and `b.w` wide, darkening what's
// drawn there (multiplied in), in two flat steps.
@fragment
fn fs_shadow(v: VOut) -> FOut {
    let s = v.pos.xy - vec2<f32>(g.origin) - vec2<f32>(2.0);
    let w0 = vec3<f32>((s.x * 0.5 + s.y) * 0.5, (s.y - s.x * 0.5) * 0.5, 0.0);
    // Where this pixel's line meets the ground plane.
    let p = w0 + vec3<f32>(v.a.z);
    let d = p.xy - v.a.xy;
    let u = dot(d, v.facing.xy) / v.a.w;
    let w = dot(d, v.facing.zw) / v.b.w;
    let r2 = u * u + w * w;
    if r2 > 1.0 { discard; }
    let k = select(v.albedo.x, v.albedo.y, r2 > 0.45);
    var out: FOut;
    out.colour = vec4<f32>(k, k, k, 1.0);
    // Multiplied in like the colour: 1 leaves the figure mask as it was.
    out.mask = vec4<f32>(1.0);
    out.edge = vec4<f32>(1.0);
    // A little above the ground, so the grass blades it lies among darken too.
    out.depth = clamp((dot(p, vec3<f32>(1.0)) + 1.2 - g.depth_off) / g.depth_div, 0.0, 1.0);
    return out;
}

// ---------------------------------------------------------------------------
// Outlines: a 1 px dark line around each figure, drawn on the pixels just
// outside it (where nothing nearer stands), and inside a figure where a
// limb passes well in front of its body.

@group(0) @binding(1) var mask: texture_2d<f32>;
@group(0) @binding(2) var edge_colour: texture_2d<f32>;

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    var pts = array<vec2<f32>, 3>(vec2(-1., -1.), vec2(3., -1.), vec2(-1., 3.));
    return vec4<f32>(pts[vi], 0.0, 1.0);
}

fn mask_at(p: vec2<i32>) -> vec4<f32> {
    let s = vec2<i32>(g.native_size);
    if p.x < 0 || p.y < 0 || p.x >= s.x || p.y >= s.y { return vec4<f32>(0.0); }
    return textureLoad(mask, p, 0);
}

// A limb this many cells (of depth key) in front of what's behind it gets
// a line along its edge.
const LIMB_STEP: f32 = 2.5;

struct OOut {
    @location(0) colour: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@fragment
fn fs_outline(@builtin(position) pos: vec4<f32>) -> OOut {
    let p = vec2<i32>(floor(pos.xy));
    let here = mask_at(p);
    var best = -1.0;
    var colour = g.outline.rgb;
    var soft = false;
    let step = LIMB_STEP / g.depth_div;
    for (var k = 0; k < 4; k += 1) {
        var d = vec2<i32>(1, 0);
        if k == 1 { d = vec2<i32>(-1, 0); }
        if k == 2 { d = vec2<i32>(0, 1); }
        if k == 3 { d = vec2<i32>(0, -1); }
        for (var r = 1; r <= 2; r += 1) {
            let q = p + r * d;
            let m = mask_at(q);
            if m.r <= 0.0 { continue; }
            let style = i32(m.b + 0.5);
            if style == 3 { continue; }
            if style == 0 {
                // Outside a figure, or on a farther part of one (another
                // figure, or its own body behind a limb).
                if r == 1 && (here.r <= 0.0 || m.g > here.g + step) { best = max(best, m.g); }
                continue;
            }
            // Art-pixel outlines (2 px), outside the figure only.
            if here.r > 0.0 { continue; }
            if style == 2 {
                // Soft: none on the lit (top) side, i.e. above the figure.
                if k == 2 { continue; }
                if m.g > best { colour = textureLoad(edge_colour, q, 0).rgb; soft = true; }
            }
            best = max(best, m.g);
        }
    }
    if best < 0.0 { discard; }
    var out: OOut;
    // Alpha 0: the final pass then keeps this as outline and draws no
    // second line beside it against the sky.
    // Alpha 0: the final pass keeps a dark outline as outline. A soft one
    // is solid colour (alpha 1), or that pass would paint it dark.
    out.colour = vec4<f32>(colour, select(0.0, 1.0, soft));
    out.depth = best;
    return out;
}
