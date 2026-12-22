// The globe: a cube-sphere planet (decision 20.9) drawn as a pixel-art ball.
//
// Pass 1 (fs_globe) draws into a small native image: per pixel, a ray from
// an orthographic camera hits the unit sphere; the hit point picks the
// nearest cube-face cell (equiangular map), whose colour, relief, cloud and
// lights are lit by the sun in steps. Cloud cover, bilinear between cells,
// thresholds a fixed noise pattern, so partial cover draws as broken cloud.
// Alpha marks the ball (for the outline).
// Pass 2 (fs_up) scales it up by a whole number and draws a dark outline
// where the ball meets space.

struct G {
    // Columns of the view → planet rotation: where the view's x (right),
    // y (up) and z (towards the viewer) point in the planet frame.
    rot_x: vec4<f32>,
    rot_y: vec4<f32>,
    rot_z: vec4<f32>,
    // Unit vector towards the sun, planet frame.
    sun: vec4<f32>,
    // Ball centre (native px), radius (native px), atmosphere rim (native px).
    ball: vec4<f32>,
    // native width, height; cells per face edge N; upscale.
    size: vec4<u32>,
    // flags (1 faces, 2 grid lines), seed for stars, -, -.
    mode: vec4<u32>,
    // exposure, ambient (night), light steps per stop, cloud opacity.
    light: vec4<f32>,
    // outline colour (sRGB), encode: w = 1 if the output target is sRGB.
    outline: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: G;
@group(0) @binding(1) var surf: texture_2d_array<f32>;
@group(0) @binding(2) var relief: texture_2d_array<f32>;
@group(0) @binding(3) var cloud: texture_2d_array<f32>;

const PI: f32 = 3.14159265;
const FLAG_FACES: u32 = 1u;
const FLAG_GRID: u32 = 2u;

// Each face's normal, u and v (keep in step with cube.rs FRAMES).
fn face_n(f: i32) -> vec3<f32> {
    switch f {
        case 0: { return vec3(1., 0., 0.); }
        case 1: { return vec3(0., 1., 0.); }
        case 2: { return vec3(-1., 0., 0.); }
        case 3: { return vec3(0., -1., 0.); }
        case 4: { return vec3(0., 0., 1.); }
        default: { return vec3(0., 0., -1.); }
    }
}
fn face_u(f: i32) -> vec3<f32> {
    switch f {
        case 0, 2: { return vec3(0., 1., 0.); }
        default: { return vec3(1., 0., 0.); }
    }
}
fn face_v(f: i32) -> vec3<f32> {
    switch f {
        case 4, 5: { return vec3(0., 1., 0.); }
        default: { return vec3(0., 0., 1.); }
    }
}

fn face_of(d: vec3<f32>) -> i32 {
    let a = abs(d);
    if a.x >= a.y && a.x >= a.z { return select(2, 0, d.x > 0.0); }
    if a.y >= a.z { return select(3, 1, d.y > 0.0); }
    return select(5, 4, d.z > 0.0);
}

// The cell (i, j, face) a direction falls in.
fn cell_of(d: vec3<f32>) -> vec3<i32> {
    let f = face_of(d);
    let dn = dot(d, face_n(f));
    let a = atan(dot(d, face_u(f)) / dn);
    let b = atan(dot(d, face_v(f)) / dn);
    let n = i32(g.size.z);
    let k = f32(n) / (0.5 * PI);
    let i = clamp(i32(floor((a + 0.25 * PI) * k)), 0, n - 1);
    let j = clamp(i32(floor((b + 0.25 * PI) * k)), 0, n - 1);
    return vec3<i32>(i, j, f);
}

fn to_planet(v: vec3<f32>) -> vec3<f32> { return g.rot_x.xyz * v.x + g.rot_y.xyz * v.y + g.rot_z.xyz * v.z; }

fn bayer(p: vec2<i32>) -> f32 {
    let m = array<f32, 16>(0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.);
    let q = vec2<i32>(p.x & 3, p.y & 3);
    return (m[q.y * 4 + q.x] + 0.5) / 16.0;
}

fn hash2(p: vec2<i32>) -> f32 {
    var h = u32(p.x) * 374761393u + u32(p.y) * 668265263u + g.mode.y * 2246822519u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    h = h ^ (h >> 16u);
    return f32(h & 0xffffu) / 65535.0;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}
fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}
fn tonemap(c: vec3<f32>) -> vec3<f32> {
    let x = c * 0.9;
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

// Pixel art shades in steps: snap brightness to 1/steps of a stop (as fv-render).
fn stepped(c: vec3<f32>) -> vec3<f32> {
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    if l <= 0.0 { return c; }
    let s = exp2(round(log2(l) * g.light.z) / g.light.z);
    return c * (s / l);
}

const ATMOSPHERE: vec3<f32> = vec3<f32>(0.30, 0.55, 1.0);
const SPACE: vec3<f32> = vec3<f32>(0.006, 0.005, 0.012);
const CITY: vec3<f32> = vec3<f32>(1.0, 0.70, 0.32);

// The sun's colour near the horizon reddens.
fn sun_colour(d: f32) -> vec3<f32> {
    return mix(vec3<f32>(1.0, 0.45, 0.22), vec3<f32>(1.0, 0.97, 0.92), smoothstep(-0.02, 0.28, d));
}

// Cloud cover (0–1) at a direction, bilinear between cell centres. A
// neighbour centre past the face's edge is found by its direction, so the
// cover runs on across face edges without a seam.
fn cover_cell(f: i32, i: i32, j: i32) -> f32 {
    let n = i32(g.size.z);
    if i >= 0 && j >= 0 && i < n && j < n { return textureLoad(cloud, vec2<i32>(i, j), f, 0).r; }
    let k = 0.5 * PI / f32(n);
    let a = tan(-0.25 * PI + (f32(i) + 0.5) * k);
    let b = tan(-0.25 * PI + (f32(j) + 0.5) * k);
    let c = cell_of(normalize(face_n(f) + a * face_u(f) + b * face_v(f)));
    return textureLoad(cloud, c.xy, c.z, 0).r;
}
fn cover_at(d: vec3<f32>) -> f32 {
    let f = face_of(d);
    let dn = dot(d, face_n(f));
    let k = f32(g.size.z) / (0.5 * PI);
    let x = (atan(dot(d, face_u(f)) / dn) + 0.25 * PI) * k - 0.5;
    let y = (atan(dot(d, face_v(f)) / dn) + 0.25 * PI) * k - 0.5;
    let x0 = floor(x);
    let y0 = floor(y);
    let t = vec2<f32>(x - x0, y - y0);
    let i = i32(x0);
    let j = i32(y0);
    let lo = mix(cover_cell(f, i, j), cover_cell(f, i + 1, j), t.x);
    let hi = mix(cover_cell(f, i, j + 1), cover_cell(f, i + 1, j + 1), t.x);
    return mix(lo, hi, t.y);
}

// A fixed cloud pattern on the sphere: value noise in 3D on the unit
// sphere (no face seams), a few octaves, features several pixels across.
fn hash3(p: vec3<i32>) -> f32 {
    var h = u32(p.x) * 0x8da6b343u + u32(p.y) * 0xd8163841u + u32(p.z) * 0xcb1ab31fu + 0x9e3779b9u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    h = h ^ (h >> 16u);
    return f32(h & 0xffffu) / 65535.0;
}
fn vnoise(p: vec3<f32>) -> f32 {
    let i = vec3<i32>(floor(p));
    let f = p - floor(p);
    let u = f * f * (3.0 - 2.0 * f);
    let x00 = mix(hash3(i), hash3(i + vec3(1, 0, 0)), u.x);
    let x10 = mix(hash3(i + vec3(0, 1, 0)), hash3(i + vec3(1, 1, 0)), u.x);
    let x01 = mix(hash3(i + vec3(0, 0, 1)), hash3(i + vec3(1, 0, 1)), u.x);
    let x11 = mix(hash3(i + vec3(0, 1, 1)), hash3(i + vec3(1, 1, 1)), u.x);
    return mix(mix(x00, x10, u.y), mix(x01, x11, u.y), u.z);
}
const CLOUD_FREQ: f32 = 6.0;
fn cloud_noise(d: vec3<f32>) -> f32 {
    let v = vnoise(d * CLOUD_FREQ) + 0.5 * vnoise(d * (2.0 * CLOUD_FREQ) + vec3(17.3, -9.1, 4.7))
          + 0.25 * vnoise(d * (4.0 * CLOUD_FREQ) + vec3(-5.9, 23.1, -13.3));
    return v / 1.75;
}
// The pattern's value at eighths of its area (measured over the sphere), so
// a cover c thresholds it to about a share c of cloud.
fn cloud_rank(v: f32, w: f32) -> vec2<f32> {
    let q = array<f32, 9>(0.104, 0.3537, 0.4106, 0.4563, 0.4960, 0.5350, 0.5777, 0.6348, 0.886);
    var k = 0;
    for (var m = 1; m < 8; m += 1) { if v >= q[m] { k = m; } }
    let s = 0.125 / (q[k + 1] - q[k]);
    return vec2<f32>(clamp((f32(k) + (v - q[k]) * s / 0.125) / 8.0, 0.0, 1.0), w * s);
}
// Broken cloud: how much of a pixel at direction d (sphere units per pixel
// px) is cloud. A share `cover` of the area is cloud, with an edge about a
// pixel wide; cover 0 is clear, cover 1 is all cloud.
fn cloud_mask(d: vec3<f32>, px: f32) -> f32 {
    let c = cover_at(d);
    // The pattern's slope near the threshold is about 2.35 per sphere unit
    // (measured over 2M points), so this makes the edge about 1.5 pixels.
    let r = cloud_rank(cloud_noise(d), 0.6 * CLOUD_FREQ * px);
    let w = max(r.y, 1e-4);
    let t = (1.0 - c) * (1.0 + w) - 0.5 * w;
    return clamp((r.x - t) / w + 0.5, 0.0, 1.0);
}

struct Out { @location(0) colour: vec4<f32>, };

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    var pts = array<vec2<f32>, 3>(vec2(-1., -1.), vec2(3., -1.), vec2(-1., 3.));
    return vec4<f32>(pts[vi], 0.0, 1.0);
}

// The view-space point of a native pixel on the unit ball (z < 0: missed).
fn ball_point(px: vec2<i32>) -> vec3<f32> {
    let q = (vec2<f32>(px) + 0.5 - g.ball.xy) / g.ball.z * vec2<f32>(1.0, -1.0);
    let r2 = dot(q, q);
    return vec3<f32>(q, select(-1.0, sqrt(max(1.0 - r2, 0.0)), r2 <= 1.0));
}

@fragment
fn fs_globe(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let px = vec2<i32>(floor(pos.xy));
    let vp = ball_point(px);
    let sun = g.sun.xyz;
    let exposure = g.light.x;
    if vp.z < 0.0 {
        // Space: the atmosphere's rim, then stars.
        let q = vp.xy;
        let r = length(q);
        let h = g.ball.w / g.ball.z;
        var rgb = SPACE;
        var cover = 0.0;
        if r < 1.0 + h {
            let nl = to_planet(vec3<f32>(q / r, 0.0));
            let t = 1.0 - (r - 1.0) / h;
            let glow = t * smoothstep(-0.2, 0.35, dot(nl, sun));
            // Dithered steps, as pixel art; the lit rim counts as the
            // ball, so the outline goes round it.
            let a = clamp(floor(glow * 3.0 + bayer(px)) / 3.0, 0.0, 1.0);
            rgb = mix(rgb, stepped(ATMOSPHERE * 0.45 * exposure), a);
            if a > 0.0 { cover = 1.0; }
        } else {
            let s = hash2(px);
            if s > 0.9965 { rgb = vec3<f32>(mix(0.25, 0.9, (s - 0.9965) / 0.0035)); }
        }
        return vec4<f32>(to_srgb(tonemap(rgb)), cover);
    }
    let np = normalize(to_planet(vp));
    let cell = cell_of(np);
    // Light each cell as one flat square (crisp pixel art close up): use
    // the direction through the cell's centre, not the pixel's.
    let k = 0.5 * PI / f32(g.size.z);
    let ac = tan(-0.25 * PI + (f32(cell.x) + 0.5) * k);
    let bc = tan(-0.25 * PI + (f32(cell.y) + 0.5) * k);
    let n = normalize(face_n(cell.z) + ac * face_u(cell.z) + bc * face_v(cell.z));
    let s = textureLoad(surf, cell.xy, cell.z, 0);
    let rel = textureLoad(relief, cell.xy, cell.z, 0);
    let mat = u32(round(s.a * 255.0));
    let albedo = to_linear(s.rgb);
    // Relief: the ground's slope (per face axis) tilts the normal.
    let fu = face_u(cell.z);
    let fv = face_v(cell.z);
    let tu = normalize(fu - dot(fu, n) * n);
    let tv = normalize(fv - dot(fv, n) * n);
    let slope = (rel.rg - vec2<f32>(0.5)) * 2.0;
    let nn = normalize(n - slope.x * tu - slope.y * tv);
    let d = dot(n, sun);
    let day = smoothstep(-0.04, 0.06, d);
    let sc = sun_colour(d);
    // Cloud shadow: the cloud a little towards the sun.
    let delta = 0.5 * PI / f32(g.size.z);
    // Sphere units per native pixel here (wider towards the limb).
    let pxs = 1.0 / (g.ball.z * max(vp.z, 0.25));
    let ns = normalize(np + (sun - d * np) * delta * 1.5);
    let shade = 1.0 - 0.5 * cloud_mask(ns, pxs) * g.light.w;
    let lit = max(dot(nn, sun), 0.0) * day * shade;
    var rgb = albedo * (sc * lit + vec3<f32>(0.35, 0.45, 0.8) * g.light.y);
    // Sun glint on open water.
    let view_dir = g.rot_z.xyz;
    if mat == 0u {
        let hv = normalize(sun + view_dir);
        let spec = pow(max(dot(n, hv), 0.0), 400.0) * day * shade;
        rgb += sc * floor(spec * 2.0 + 0.5) / 2.0 * 0.05;
    }
    // Clouds, in dithered steps of opacity.
    let c = cloud_mask(np, pxs) * g.light.w;
    let ca = clamp(floor(c * 5.0 + bayer(px) * 0.999) / 5.0, 0.0, 0.92);
    let cloud_light = max(d * 0.8 + 0.2, 0.0) * smoothstep(-0.10, 0.04, d);
    rgb = mix(rgb, vec3<f32>(0.92, 0.93, 0.95) * (sc * cloud_light + vec3<f32>(0.35, 0.45, 0.8) * g.light.y), ca);
    // Haze towards the limb, lit by the sun.
    let mu = vp.z;
    let haze = pow(1.0 - mu, 3.0) * 0.75;
    rgb = mix(rgb, ATMOSPHERE * 0.6 * smoothstep(-0.25, 0.3, d), haze);
    rgb *= exposure;
    // Town lights on the night side (under thin cloud).
    let night = 1.0 - smoothstep(-0.12, 0.02, d);
    rgb += CITY * rel.b * night * (1.0 - 0.8 * ca) * 0.9;
    rgb = stepped(rgb);
    var out = to_srgb(tonemap(rgb));

    // Debug: the cube's structure.
    if (g.mode.x & FLAG_FACES) != 0u {
        var tint = array<vec3<f32>, 6>(vec3(1.0, 0.35, 0.3), vec3(0.35, 1.0, 0.35), vec3(0.35, 0.5, 1.0),
                                       vec3(1.0, 0.9, 0.3), vec3(1.0, 0.4, 1.0), vec3(0.3, 1.0, 1.0));
        out = mix(out, tint[cell.z] * (0.35 + 0.65 * max(d, 0.25)), 0.45);
        // Face edges: a neighbouring pixel on another face.
        var edge = false;
        for (var k = 0; k < 2; k += 1) {
            let o = select(vec2<i32>(0, 1), vec2<i32>(1, 0), k == 0);
            let vq = ball_point(px + o);
            if vq.z >= 0.0 && cell_of(normalize(to_planet(vq))).z != cell.z { edge = true; }
        }
        if edge { out = vec3<f32>(1.0, 1.0, 1.0); }
        // The 8 corners.
        let rad = 2.6 / g.ball.z;
        for (var k = 0; k < 8; k += 1) {
            let cn = normalize(vec3<f32>(select(1.0, -1.0, (k & 1) != 0), select(1.0, -1.0, (k & 2) != 0), select(1.0, -1.0, (k & 4) != 0)));
            if length(np - cn) < rad { out = vec3<f32>(1.0, 0.1, 0.15); }
        }
    }
    if (g.mode.x & FLAG_GRID) != 0u {
        let o = ball_point(px + vec2<i32>(1, 0));
        let o2 = ball_point(px + vec2<i32>(0, 1));
        var line = false;
        if o.z >= 0.0 && any(cell_of(normalize(to_planet(o))) != cell) { line = true; }
        if o2.z >= 0.0 && any(cell_of(normalize(to_planet(o2))) != cell) { line = true; }
        if line { out = out * 0.6; }
    }
    return vec4<f32>(out, 1.0);
}

// ---------------------------------------------------------------------------
// Pass 2: scale up, outline.

@group(0) @binding(4) var native: texture_2d<f32>;

fn coverage(p: vec2<i32>) -> f32 {
    let s = vec2<i32>(g.size.xy);
    if p.x < 0 || p.y < 0 || p.x >= s.x || p.y >= s.y { return 0.0; }
    return textureLoad(native, p, 0).a;
}

@fragment
fn fs_up(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(pos.xy)) / i32(g.size.w);
    let c = textureLoad(native, p, 0);
    var rgb = c.rgb;
    let edge = c.a < 0.5 && max(max(coverage(p + vec2(1, 0)), coverage(p - vec2(1, 0))),
                                max(coverage(p + vec2(0, 1)), coverage(p - vec2(0, 1)))) > 0.5;
    if edge { rgb = g.outline.rgb; }
    if g.outline.w > 0.5 { rgb = to_linear(rgb); }
    return vec4<f32>(rgb, 1.0);
}
