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

// The globals (struct Globals, binding 0) and `shown`, shared with
// shader.wgsl, are in light.wgsl, which lib.rs puts in front of this file.

// The depth of the block or tuft surface each native pixel shows
// (shader.wgsl `fs_block`), 0 where none. The depth buffer holds one key
// per sprite, up to 2 cells behind the face a pixel shows (3s for a
// coarse block of s): a figure, or its shadow or outline, just behind a
// face would pass that test and show through it.
@group(0) @binding(2) var surface: texture_2d<f32>;

// Is depth `d` behind the block surface drawn at native pixel `p`?
// (A thousandth of a cell's slack, so a foot on a top face stays.)
fn behind_surface(p: vec4<f32>, d: f32) -> bool {
    // Unpacked from three bytes (shader.wgsl's pack_depth); 0 where nothing.
    let b = vec3<u32>(round(textureLoad(surface, vec2<i32>(floor(p.xy)), 0).rgb * 255.0));
    let s = f32(b.x | (b.y << 8u) | (b.z << 16u)) / 16777215.0;
    return s > d + 0.001 / g.depth_div;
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
    // Toward the fire lighting it (xyz), and the fire's share of its light (w).
    @location(8) fire: vec4<f32>,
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
    @location(8) @interpolate(flat) fire: vec4<f32>,
};

const EYES: u32 = 1u;     // a face with eyes toward `facing` (a person's head)
const HAIR: u32 = 2u;     // hair over the crown and back of the head (alt colour)
const SHOES: u32 = 4u;    // the last stretch toward `b` is a shoe (alt colour)
const SIDE_EYE: u32 = 8u; // an animal's eye on each side near `a`
const LOWER: u32 = 16u;   // trousers: the cloth drawn darker than the shirt
const PATCH: u32 = 32u;   // a mark: only the mark_span is drawn, in `albedo`
// Figure looks (figures.rs `FigureLook`; 0 of these: the current look).
const LOOK_PIXEL: u32 = 64u;   // art pixels of 2 × 2, three hue-shifted tones, 2 px outline
const LOOK_NOLINE: u32 = 128u; // no outline; the edge facing the light lit instead
const LOOK_MIN: u32 = 256u;    // two tones a colour
const LOOK_BIG: u32 = 512u;    // art pixels of 3 × 3
const K: f32 = 1.0;            // cells to 10 cm (figures.rs sets it): an art pixel is as many times that
const SPOTS: u32 = 1024u;      // a mark in spots of mark_span.w cells, one in three
const RIM_GLOW: f32 = 0.8;     // B2 at dusk: how much the low sky lights the body's outer edge
// Firelight on a figure: the share on a face turned away from the fire and
// on one turned straight to it, of the light on the ground at its feet.
// That ground, a metre or two from a fire whose flames stand a few tens of
// centimetres high, takes the fire's light at a grazing angle; a face
// turned square to it takes about three times as much.
const FIRE_BACK: f32 = 0.35;
const FIRE_FRONT: f32 = 2.6;
// A fire is no point: its flames and the ground lit round it light faces a
// little past side-on too, so a figure with its back to the camera shows a
// warm edge (how far past side-on, as a share of a right angle).
const FIRE_WRAP: f32 = 0.3;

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
    // (Two pixels more in the art-pixel looks, whose blocks reach past it.)
    let margin = select(1.0, 1.0 + 2.0 * K, (u32(bone.albedo.w + 0.5) & LOOK_PIXEL) != 0u);
    let ra = vec2<f32>(2.8285 * bone.a.w, 2.4495 * bone.a.w) + vec2<f32>(margin);
    let rb = vec2<f32>(2.8285 * bone.b.w, 2.4495 * bone.b.w) + vec2<f32>(margin);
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
    out.fire = bone.fire;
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

struct FOut {
    @location(0) colour: vec4<f32>,
    // Which figure (r, its number + 1) and its depth here (g), for outlines.
    @location(1) mask: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

// Key light for the figures' own shading, chosen so a top, a +y and a +x
// facing surface shade as the cells' faces do (1, 0.82, 0.66).
const KEY = vec3<f32>(0.205, 0.504, 0.840);

@fragment
fn fs_bone(v: VOut) -> FOut {
    let flags = u32(v.albedo.w + 0.5);
    // The pixel looks draw in art pixels of 2 × 2 (or 3 × 3): every pixel
    // of a block sees what the block's centre sees. Blocks sit on the
    // camera's origin, so they move with the world as the view pans.
    var at = v.pos.xy;
    let o = vec2<f32>(g.origin);
    if (flags & LOOK_BIG) != 0u { at = floor((at - o) / (3.0 * K)) * 3.0 * K + o + vec2<f32>(1.5 * K); }
    else if (flags & LOOK_PIXEL) != 0u { at = floor((at - o) / (2.0 * K)) * 2.0 * K + o + vec2<f32>(K); }
    // This pixel's centre, relative to the camera, as a world line.
    let s = at - vec2<f32>(g.origin) - vec2<f32>(2.0);
    let w0 = vec3<f32>((s.x * 0.5 + s.y) * 0.5, (s.y - s.x * 0.5) * 0.5, 0.0);
    // Start the ray in front of the bone (larger key) and cast it away from
    // the camera.
    let top = max(dot(v.a.xyz, vec3<f32>(1.0)), dot(v.b.xyz, vec3<f32>(1.0))) + 2.0 * max(v.a.w, v.b.w) + 1.0;
    let ro = w0 + vec3<f32>((top - s.y) / 3.0);
    let rd = -vec3<f32>(0.57735027);
    let hit = round_cone(ro, rd, v.a.xyz, v.b.xyz, v.a.w, v.b.w);
    if hit.x < 0.0 || hit.x > 1e19 { discard; }
    let p = ro + rd * hit.x;
    let n = hit.yzw;
    let key = dot(p, vec3<f32>(1.0));
    let depth = clamp((key - g.depth_off) / g.depth_div, 0.0, 1.0);
    if behind_surface(v.pos, depth) { discard; }

    if (flags & PATCH) != 0u {
        let ba = v.b.xyz - v.a.xyz;
        let along = select(0.5, dot(p - v.a.xyz, ba) / max(dot(ba, ba), 1e-6), dot(ba, ba) > 1e-6);
        let d = v.mark_dir.xyz;
        if along < v.mark_span.x || along > v.mark_span.y { discard; }
        if dot(d, d) > 0.0 && dot(n, d) < v.mark_span.z { discard; }
        if (flags & SPOTS) != 0u {
            // Along the body from `a`, and down its side from the spine:
            // fixed to the coat, so the spots move with the animal.
            let h = max(v.mark_span.w, 1e-3);
            let u = floor(along * length(ba) / h + 0.5);
            let w = floor(acos(clamp(n.z, -1.0, 1.0)) * v.a.w / h + 0.5);
            // One in three along each row, each row set over from the last.
            if (i32(abs(u)) + i32(w)) % 3 != 1 { discard; }
        }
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
    var shade = 0.55 + 0.536 * dot(n, KEY);
    // Pixel art: shade in a few flat steps.
    shade = max(0.45, round(shade * 4.0) / 4.0);
    // Lit as a cell's face turned the same way is (top 1, sides about half).
    sky_seen = 0.5 + 0.5 * max(n.z, 0.0);
    // Firelight comes from the fire: the side facing it takes more of the
    // fire's share of the light, the side away less (figures.rs `fire_toward`;
    // a fire it can't see, behind a wall or a roof, gives it none).
    fire_near = select(0.0, 1.0, v.fire.w > 0.0);
    // (The night sky's share of its light: figures.rs `bones`.)
    sky_share = v.mark_dir.w;
    let facing_fire = clamp((dot(n, v.fire.xyz) + FIRE_WRAP) / (1.0 + FIRE_WRAP), 0.0, 1.0);
    let fl = v.light.rgb * (1.0 - v.fire.w + v.fire.w * (FIRE_BACK + (FIRE_FRONT - FIRE_BACK) * facing_fire));
    var col = albedo * shown(fl) * shade;
    if (flags & LOOK_PIXEL) != 0u {
        // Three tones a colour (two in the minimal look), hue-shifted: lit
        // warmer, shade cooler; no gradient.
        let l = dot(n, KEY);
        let lit = albedo * shown(fl);
        let warm = vec3<f32>(1.06, 1.0, 0.9);
        let cool = vec3<f32>(0.88, 0.95, 1.12);
        if (flags & LOOK_MIN) != 0u {
            col = select(lit * 0.6 * cool, lit * warm, l > 0.35);
        } else if l > 0.6 { col = lit * 1.08 * warm; }
        else if l > 0.2 { col = lit * 0.8; }
        else { col = lit * 0.55 * cool; }
        // No outline: the edge that faces the light catches it.
        if (flags & LOOK_NOLINE) != 0u && l > 0.86 { col = lit * 1.3 * warm; }
        // ...and when the sun is low (from the end of civil twilight to
        // about 10° up, gone by 25°), the low sky's glow lights the back:
        // light.w, how strong that is here (figures.rs `dusk_glow`, times
        // how much sky the figure sees: none under a roof or in a hut; none
        // by day or at night). The top faces are lit as if by up to 1.5
        // times the light around the figure (brightness only, keeping the
        // body's hue), and the back, the more so toward its outer edge
        // (turned away from the camera, which looks along -(1, 1, 1)), takes
        // the low sky's light on the body's own colour, in quarter steps like
        // the flat tones: fur catching a sunset, not a halo. All the
        // no-outline looks (B2, B3, B3+).
        let low = v.light.w;
        if (flags & LOOK_NOLINE) != 0u && n.z > 0.4 && low > 0.0 {
            let want = dot(albedo * shown_mirror(v.light.rgb * (1.0 + 0.5 * low)), LUMA);
            let have = dot(col, LUMA);
            if want > have && have > 0.0 { col = col * (want / have); }
            let edge = 1.0 - smoothstep(0.15, 0.45, dot(n, vec3<f32>(0.57735)));
            let up = max(edge, 0.6 * smoothstep(0.4, 0.9, n.z));
            let glow = round(RIM_GLOW * low * up * 4.0) / 4.0;
            // In the low sky's own warm colour (the owner chose it over a
            // neutral one, 24 Dec 2026).
            col = col + albedo * g.look.sky_low.rgb * glow;
        }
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
    // Alpha 0.5 for a look without a line: solid, but the final pass draws
    // no line where it meets the sky either (only beside alpha over 0.5).
    out.colour = vec4<f32>(hazed(col, key, p.z), select(1.0, 0.5, (flags & LOOK_NOLINE) != 0u));
    // Outline style (b): 0 the current 1 px line, 1 an art pixel's (2 px),
    // 2 none.
    var style = 0.0;
    if (flags & LOOK_PIXEL) != 0u { style = 1.0; }
    if (flags & LOOK_NOLINE) != 0u { style = 2.0; }
    out.mask = vec4<f32>(v.alt.w, depth, style, 1.0);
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
    // A little above the ground, so the grass blades it lies among darken too.
    out.depth = clamp((dot(p, vec3<f32>(1.0)) + 1.2 - g.depth_off) / g.depth_div, 0.0, 1.0);
    if behind_surface(v.pos, out.depth) { discard; }
    return out;
}

// ---------------------------------------------------------------------------
// Outlines: a 1 px dark line around each figure, drawn on the pixels just
// outside it (where nothing nearer stands), and inside a figure where a
// limb passes well in front of its body.

@group(0) @binding(1) var mask: texture_2d<f32>;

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
const LIMB_STEP: f32 = 2.5 * K;
// How far (cells of depth key) a block face may stand in front of the
// figure beside it and still take its outline.
const OUTLINE_SLACK: f32 = 1.5 * K;

struct OOut {
    @location(0) colour: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@fragment
fn fs_outline(@builtin(position) pos: vec4<f32>) -> OOut {
    let p = vec2<i32>(floor(pos.xy));
    let here = mask_at(p);
    var best = -1.0;
    let step = LIMB_STEP / g.depth_div;
    for (var k = 0; k < 4; k += 1) {
        var d = vec2<i32>(1, 0);
        if k == 1 { d = vec2<i32>(-1, 0); }
        if k == 2 { d = vec2<i32>(0, 1); }
        if k == 3 { d = vec2<i32>(0, -1); }
        // The line is K pixels wide (one, at 10 cm cells). A figure drawn in
        // an art-pixel look takes its line an art pixel wide, twice that,
        // outside it only.
        for (var n = 1; n <= 2 * i32(K); n += 1) {
            let m = mask_at(p + n * d);
            if m.r <= 0.0 { continue; }
            let near = n <= i32(K);
            // Outside a figure, or on a farther part of one (another figure,
            // or its own body behind a limb). Looks drawn without a line
            // take none.
            let edge = (here.r <= 0.0 && (near || m.b > 0.5)) || (near && m.g > here.g + step);
            if m.b < 1.5 && edge { best = max(best, m.g); }
            // (From outside, the nearest is what this pixel is beside.)
            if here.r <= 0.0 { break; }
        }
    }
    if best < 0.0 { discard; }
    // Not over a block face well in front of the figure beside it (one
    // that hides the figure's own edge here). A floor is a cell of key
    // nearer a row down: a foot standing on it keeps its line below.
    if behind_surface(pos, best + OUTLINE_SLACK / g.depth_div) { discard; }
    var out: OOut;
    // Alpha 0: the final pass then keeps this as outline and draws no
    // second line beside it against the sky.
    out.colour = vec4<f32>(g.outline.rgb, 0.0);
    out.depth = best;
    return out;
}
