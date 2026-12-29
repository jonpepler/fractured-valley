// Pixel-art iso sprites for fv-core cells, drawn on the GPU.
//
// Every cell is a 4 px wide sprite (2:1 dimetric), anchored at
//   screen x = 2·(x − y),  screen y = x + y − 2·z   (plus the camera offset):
//
//    . T T .      T = top face
//    T T T T      L = the +y face (lower left)
//    L L R R      R = the +x face (lower right)
//    L L R R
//
// The quad drawn for each cell is taller than the sprite (rows −8 … 3) so grass
// blades and flames can poke above it; pixels a sprite doesn't use are thrown
// away. Everything is drawn into a small "native" image, one texel per sprite
// pixel, which the last pass blows up by an integer scale, so the result is
// exact pixel art.
//
// Colours here are linear light, already divided by the exposure, through
// one tone curve for all light, reflected or emitted (an eye can't tell
// them apart):
//   surface = albedo × curve(light / exposure) + curve(glow / exposure).
// Flames are added up linearly in their own image and the last pass puts
// the sum through the curve.

// The globals (struct Globals, binding 0) and `shown` are in light.wgsl,
// which lib.rs puts in front of this file.

// A sprite's size in cells (bits 16–23 of `cell.w`): 1 for a cell, more
// for a block drawn as one (a coarse part of the world).
fn size_of(w: i32) -> i32 { return max(1, (w >> 16) & 0xff); }

// A pixel's place in its sprite, in that sprite's own pixels: divided by
// the size, rounding down (rows above a sprite are negative).
fn sprite_px(a: vec2<i32>, s: i32) -> vec2<i32> {
    return vec2<i32>(select(a.x / s, (a.x - s + 1) / s, a.x < 0), select(a.y / s, (a.y - s + 1) / s, a.y < 0));
}


// One sprite. `cell.w` holds packed flags (see lib.rs, `flags`).
struct Inst {
    @location(0) cell: vec4<i32>,
    @location(1) albedo: vec4<f32>,
    @location(2) light: vec4<f32>,
    @location(3) glow: vec4<f32>,
    @location(4) mirror: vec4<f32>,
    // Living things (lib.rs `Sprite::living`): x = sway (cells from solid
    // support, 0 = still); y, z, w = covers on faces 0, 1, 2 (packed).
    @location(5) living: vec4<u32>,
};

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) cell: vec4<i32>,
    @location(1) @interpolate(flat) anchor: vec2<i32>,
    @location(2) @interpolate(flat) albedo: vec4<f32>,
    @location(3) @interpolate(flat) light: vec4<f32>,
    @location(4) @interpolate(flat) glow: vec4<f32>,
    @location(5) @interpolate(flat) mirror: vec4<f32>,
    @location(6) @interpolate(flat) living: vec4<u32>,
    // The night sky's share of its light (lib.rs `with_sky_share`).
    @location(7) @interpolate(flat) sky_share: f32,
};

// Flag bits (keep in step with lib.rs).
const OPEN_X: i32 = 1;      // +x neighbour lets light through
const OPEN_Y: i32 = 2;
const OPEN_Z: i32 = 4;
const TOP_AO: i32 = 8;      // something stands just behind-above the top face
const LEDGE: i32 = 16;      // the top face is on a front edge (catches light)
const SECTION_X: i32 = 32;  // the +x face is the box edge: a cut through the ground
const SECTION_Y: i32 = 64;
const WET: i32 = 128;       // open water lies on the top face (see `mirror`)
const WET_RIM_X: i32 = 16777216;  // 1 << 24: dry ground behind it on −x (the far shore)
const WET_RIM_Y: i32 = 33554432;  // 1 << 25: … on −y
const WATER: i32 = 67108864;      // 1 << 26: a cell of standing water (see `water_px`)
const SHRINK: i32 = 1073741824;   // 1 << 30: partly gone, drawn smaller (see `SHRUNK`)
const SOFT_X: i32 = 134217728;    // 1 << 27: the +x face is a gentle step's riser (not on water)
const SOFT_Y: i32 = 268435456;    // 1 << 28: … the +y face
const GROWN_THIN: i32 = 536870912; // 1 << 29: thin as it grows (twigs), not going (see lib.rs)
const SKY_SHARE_STEPS: f32 = 63.0; // lib.rs `SKY_SHARE_STEPS`
const FIRE_NEAR_SHIFT: u32 = 12u; // bits 12–15: how far within a fire's reach, 0 … 15 (its light keeps its warmth by night)

// Which face each pixel of the 4×4 sprite belongs to: -1 none, 0 top, 1 left, 2 right.
const FACE = array<i32, 16>(
    -1, 0, 0, -1,
     0, 0, 0,  0,
     1, 1, 2,  2,
     1, 1, 2,  2,
);
// A solid partly gone (eaten, rotted, burnt away) is drawn smaller, in
// whole pixels, sitting on its floor: the top comes down a row at a time,
// the sides shortening under it, to a low slab. Rows from the top, by the
// share left (`shrink_step`):
//   ⅞ … ⅝    ⅝ … ⅜    ⅜ … 0.175  below
//   . . . .  . . . .  . . . .  . . . .
//   T T T T  . T T .  . . . .  . . . .
//   L L R R  T T T T  T T T T  . T T .
//   L L R R  L L R R  L L R R  L L R R
// (12, 10, 8 and 6 pixels, the full cell's being 14; below a quarter left
// the ash flecks thin it further, as before).
const SHRUNK = array<i32, 64>(
    -1, -1, -1, -1,   0,  0,  0,  0,   1,  1,  2,  2,   1,  1,  2,  2,
    -1, -1, -1, -1,  -1,  0,  0, -1,   0,  0,  0,  0,   1,  1,  2,  2,
    -1, -1, -1, -1,  -1, -1, -1, -1,   0,  0,  0,  0,   1,  1,  2,  2,
    -1, -1, -1, -1,  -1, -1, -1, -1,  -1,  0,  0, -1,   1,  1,  2,  2,
);
// How many rows the top came down, so its pixels shade as the full top's
// rows they stand for (its front row catches the light as a ledge).
const SHRUNK_DROP = array<i32, 4>(0, 1, 1, 2);

// Which step of `SHRUNK` a cell with `left` (0 … 1) of its solid shows.
fn shrink_step(left: f32) -> i32 {
    if left > 0.625 { return 0; }
    if left > 0.375 { return 1; }
    if left > 0.175 { return 2; }
    return 3;
}

// Per-face shading, kept small: the physical light already makes tops brighter.
const FACE_SHADE = array<f32, 3>(1.0, 0.82, 0.66);
// A gentle step's riser (one cell high, natural ground on both sides): this
// share of a side face's darkening, so a slope of 10 cm steps shades
// softly by its facing instead of drawing a dark contour at every step.
const SOFT_DARK: f32 = 0.3;
// Texture: brightness steps picked per pixel, dark → light.
const RAMP = array<f32, 8>(0.80, 0.87, 0.93, 0.97, 1.0, 1.03, 1.08, 1.14);
// Ground cut by the edge of the world: its own colour at this share of a
// neutral daylight (linear).
const SECTION_FILL: f32 = 0.25;

// Surface patterns (bits 8..11 of the flags), chosen per substance in lib.rs.
const PLAIN: i32 = 0;
const STONE: i32 = 1;
const WOOD: i32 = 2;
const SOIL: i32 = 3;
const GRASS: i32 = 4;
const LEAVES: i32 = 5;
const METAL: i32 = 6;

// Integer hash (PCG-style): the same cell, pixel and tick always give the same value.
fn hash(a: u32) -> u32 {
    var s = a * 747796405u + 2891336453u;
    s = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (s >> 22u) ^ s;
}
fn hash4(a: i32, b: i32, c: i32, d: i32) -> u32 {
    return hash(u32(a) ^ hash(u32(b) ^ hash(u32(c) ^ hash(u32(d)))));
}
fn unit(h: u32) -> f32 { return f32(h & 0xffffu) / 65535.0; }

// Water's glints (WO28, view only). Sites anchored to the world (`q`, the
// screen pixel less the camera's offset), each brightening and fading in
// its own time (every 3–5 s, over a second or two, in steps of a sixth),
// never all at once. Still air: fewer glints; wind: more of them, the
// average kept. The ripples' tint (`ripple_tint`) holds still: moved a
// pixel at a time, its band edges would all step at once. (Counted in
// whole ticks, so a world years old glints as a new one.)

// Glints: the share of the surface's pixels that glint in light wind, how
// much each adds at its brightest (times the mirrored light), and the
// share of its time it is lit (`twinkle`), long, so each brightens and
// fades over a second or two rather than flashing.
const GLINT_SITES: f32 = 0.125;
const GLINT_PEAK: f32 = 2.0;
const GLINT_DUTY: f32 = 0.4;

// How much the wind stirs the water: 0.75 in still air … 1.5 from 6 m/s.
fn stirred() -> f32 { return 0.75 + 0.75 * clamp(length(g.wind.xy) / 6.0, 0.0, 1.0); }

// How bright the glint at site `s` is now, 0 … 1 in steps of a sixth:
// lit for `duty` of its own period (3–5 s, a raised cosine), so 0.5 × duty
// on average. (The steps are dithered by a fixed offset per site: the
// average is kept and nothing shimmers.)
fn twinkle(s: vec2<i32>, seed: i32, duty: f32) -> f32 {
    // (Its period, 60–100 ticks, and its place in it, in whole ticks.)
    let period = 60u + hash4(s.x, s.y, seed, 1) % 41u;
    let u = f32((g.tick % period + hash4(s.x, s.y, seed, 2) % period) % period) / f32(period);
    var bump = 0.0;
    if u < duty { bump = 0.5 - 0.5 * cos(6.2831853 * u / duty); }
    return floor(bump * 6.0 + unit(hash4(s.x, s.y, seed, 3))) / 6.0;
}

// A glint factor averaging 1 + `extra`: a few sites of the pattern
// (`GLINT_SITES` of them in light wind, more as it blows) glint up to
// `GLINT_PEAK` over the steady mirror, the rest of the surface a shade
// under 1 + `extra`, so the average is kept.
fn glint_by(q: vec2<i32>, seed: i32, extra: f32) -> f32 {
    let s = q;
    let sites = GLINT_SITES * stirred();
    var glint = 0.0;
    if unit(hash4(s.x, s.y, seed, 4)) < sites { glint = GLINT_PEAK * twinkle(s, seed, GLINT_DUTY); }
    return 1.0 + extra - GLINT_PEAK * sites * 0.5 * GLINT_DUTY + glint;
}

// The sky's colours as ripples mirror them, tilted toward the low sky
// (bands across the water, held still, in steps of
// a third), keeping the mirrored light's brightness on average. 1 where
// the surface mirrors no sky (a bank).
const RIPPLE_TINT: f32 = 0.6;
fn ripple_tint(q: vec2<i32>, sky: f32) -> vec3<f32> {
    let s = vec2<f32>(q);
    // (Long and thin, as ripples lie: a dozen pixels by one or two.)
    let band = clamp(floor(value_noise(s / vec2<f32>(12.0, 1.5), 91) * 4.0) / 3.0, 0.0, 1.0);
    let lo = g.look.sky_low.rgb;
    let hi = g.look.sky_top.rgb;
    // (The camera looks down about 30°, so still water mirrors the sky
    // that far up, mostly the high sky's colour: ripples tilt it a little
    // toward the low sky, up to halfway.)
    // (Each at the same brightness: only their colours mix, the mirrored
    // light keeps its own.)
    let at = 0.15 + 0.35 * band;
    let lh = dot(hi, LUMA);
    let ll = dot(lo, LUMA);
    if lh < 1e-4 || ll < 1e-4 { return vec3<f32>(1.0); }
    let tint = mix(hi / lh, lo / ll, at);
    return mix(vec3<f32>(1.0), tint, RIPPLE_TINT * clamp(sky, 0.0, 1.0));
}

// Smooth noise on a grid, 0..1, for smoke and flames (screen space, so it is
// continuous from one cell's sprite to the next).
fn value_noise(p: vec2<f32>, seed: i32) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = unit(hash4(i.x, i.y, seed, 0));
    let b = unit(hash4(i.x + 1, i.y, seed, 0));
    let c = unit(hash4(i.x, i.y + 1, seed, 0));
    let d = unit(hash4(i.x + 1, i.y + 1, seed, 0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// 4×4 ordered dither, 0..1.
const BAYER = array<f32, 16>(0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.);
fn bayer(p: vec2<i32>) -> f32 { return (BAYER[(p.y & 3) * 4 + (p.x & 3)] + 0.5) / 16.0; }


// ---------------------------------------------------------------------------
// Living things on cells (WO28, view only): foliage swaying in the wind and
// moss, lichen, mould and algae on faces.

// The most a swaying tuft is drawn off its place, native pixels.
const SWAY_MAX: f32 = 3.0;

// How far (whole native pixels) the pixel of a swaying tuft at sprite row
// `row` (-1 blade tips … 3 base) is drawn off its place. The tuft stands
// `living.x` cells from its solid support (1 = grass on soil, more toward
// a crown's edge), so its tips are that high up a bending stem.
//  - It leans downwind with the square of the wind's speed and oscillates
//    at its own frequency: grass about 1.6 Hz, a crown's outer twigs slower.
//  - Gusts are patches a few metres across carried downwind at the wind's
//    speed: they strengthen the lean and swing where they pass, so you see
//    them sweep across a field (gust 0: steady wind, 1: very patchy).
//  - The swing's phase travels with the wind too, plus a little per cell.
fn sway_shift(v: VOut, row: i32) -> vec2<i32> {
    let d = sway(v, row);
    return vec2<i32>(round(d.x * d.yz));
}

// The sway at sprite row `row`: x = how far downwind (native pixels, + is
// downwind), yz = the downwind direction on screen. 0 without wind.
fn sway(v: VOut, row: i32) -> vec3<f32> {
    let h = sway_cells(v);
    let speed = length(g.wind.xy);
    if h == 0u || speed <= 0.0 { return vec3<f32>(0.0); }
    let dir = g.wind.xy / speed;
    let t = g.wind.w;
    let cell = vec2<f32>(f32(v.cell.x), f32(v.cell.y));
    // Along and across the wind, in cells (10 cm); the wind covers 10 cells per m.
    let along = dot(cell, dir);
    let across = dot(cell, vec2<f32>(-dir.y, dir.x));
    let env = gust_at(along, across, speed, t);
    // This pixel's height up the stem, cells.
    let hf = f32(h - 1u) + clamp(f32(3 - row) / 4.0, 0.0, 1.0);
    let jitter = unit(hash4(v.cell.x, v.cell.y, v.cell.z, 41));
    let s = min(speed / 6.0, 1.6);
    var d = 0.0;
    if pattern(v) == GRASS {
        // Blades: lean with the gusts and swing at about 1.6 Hz, in a wave
        // running downwind, tips most.
        let phase = 6.2831853 * 1.6 * (t - along / (speed * 10.0)) + jitter * 0.7;
        d = 1.6 * pow(hf, 0.85) * (0.6 * s * s * env + s * (0.3 + 0.7 * env) * sin(phase));
    } else {
        // A crown: the whole of it sways slowly and only a little (the
        // tree is stiff), its outer twigs more; on top of that each leafy
        // cell flutters on its own, fast and small, more in a gust.
        let freq = 0.5 + 0.3 / f32(h);
        let phase = 6.2831853 * freq * (t - along / (speed * 10.0)) + jitter * 0.6;
        let sway = 0.22 * pow(hf, 0.8) * (0.6 * s * s * env + s * (0.3 + 0.7 * env) * sin(phase));
        let flutter_f = 1.2 + 1.2 * unit(hash4(v.cell.x, v.cell.y, v.cell.z, 43));
        let flutter = 0.75 * s * env * min(hf / 2.0, 1.0) * sin(6.2831853 * (flutter_f * t + jitter));
        d = sway + flutter;
    }
    d = clamp(d, -SWAY_MAX, SWAY_MAX);
    // Downwind on screen: world (x, y) shows as (2(x − y), x + y).
    let sdir = normalize(vec2<f32>(2.0 * (dir.x - dir.y), dir.x + dir.y));
    return vec3<f32>(d, sdir);
}

// How strong the wind is here and now, as a share of its mean (mean 1):
// gusts are patches a few metres across carried downwind at the wind's
// speed (gust 0: steady, 1: very patchy).
fn gust_at(along: f32, across: f32, speed: f32, t: f32) -> f32 {
    let travel = speed * 10.0 * t;
    let n = value_noise(vec2<f32>((along - travel) / 22.0, across / 36.0), 31);
    return max(0.0, 1.0 - g.wind.z + g.wind.z * 2.2 * (n - 0.05));
}

// A cover's look at one pixel of a face.
struct CoverPx {
    hit: bool,
    albedo: vec3<f32>,
    shade: f32,
};

fn srgb(c: vec3<f32>) -> vec3<f32> { return pow(c / 255.0, vec3<f32>(2.2)); }

// `cv` the packed cover (lib.rs `pack_cover`), `coat` a fur coat's colour
// (lib.rs `CellCovers`: sRGB in bits 8–31), `face` 0 top / 1 / 2 sides,
// `p` the pixel in its sprite, `q` the native pixel (world-anchored, so
// clumps run on from cell to cell), `under` the surface's own albedo.
// Coverage: a clumpy noise below a threshold that rises with `amount`, so
// colonies grow out of patches rather than as salt and pepper.
fn cover_px(cv: u32, coat: u32, face: i32, p: vec2<i32>, q: vec2<i32>, under: vec3<f32>, edge: bool, joint: bool, cell_r: f32) -> CoverPx {
    var out = CoverPx(false, under, 1.0);
    let kind = cv >> 24u;
    let amount = f32(cv & 0xffu) / 255.0;
    let depth = f32((cv >> 8u) & 0xffu) / 255.0;
    let wet = f32((cv >> 16u) & 0xffu) / 255.0;
    let sp = vec2<f32>(q);
    // The noises below sit mostly in 0.2 … 0.8 (mean 0.5), so this maps
    // amount roughly onto the share covered.
    let thr = 0.14 + 0.74 * amount;
    let px_hash = hash4(q.x, q.y, i32(kind), 77);
    if kind == 1u {
        // Moss: cushions. Wet moss is plump and rich green; dry moss (it
        // dries out and goes dormant) is dull olive-brown and flatter.
        // Cushions (2–4 px) within larger patches, so partial cover reads
        // as separate cushions on bare stone, not a tint. Each cell carries
        // a little more or less (stable), joints and a side face's lower
        // row more, its upper row less.
        let n = value_noise(sp / 2.2, 51) * 0.55 + value_noise(sp / 7.0, 54) * 0.35 + value_noise(sp / 1.1, 52) * 0.1;
        var t = thr + (cell_r - 0.5) * 0.16;
        if face > 0 { t += select(-0.05, 0.05, p.y == 3); }
        if joint { t += 0.2; }
        if n > t { return out; }
        let inner = t - n;
        let base = mix(srgb(vec3(116., 112., 70.)), srgb(vec3(54., 98., 26.)), wet);
        let dark = mix(srgb(vec3(84., 80., 52.)), srgb(vec3(30., 62., 18.)), wet);
        let light = mix(srgb(vec3(140., 134., 90.)), srgb(vec3(104., 150., 42.)), wet);
        let plump = (0.35 + 0.65 * wet) * (0.4 + 0.6 * depth);
        out.hit = true;
        out.albedo = base;
        // Clump edges sink into shade, dithered.
        if inner < 0.1 && bayer(q) < 0.6 { out.albedo = dark; }
        // Cushion tops catch the light; plumper moss shows more of them.
        let bump = value_noise(sp / 1.6, 53);
        if inner > 0.08 && bump > 0.72 - 0.22 * plump { out.albedo = light; out.shade = 1.0 + 0.12 * plump; }
        // A cushion rolling over the top edge of a face.
        if edge && inner > 0.05 && bump > 0.5 - 0.2 * plump { out.albedo = light; out.shade = 1.0 + 0.1 * plump; }
        return out;
    }
    if kind == 2u {
        // Lichen: small scattered rosettes (a paler rim at the growing
        // edge), mostly grey-green, some pale yellow-orange; scarcer where
        // it's wet (moss and algae win there).
        let n = value_noise(sp / 1.6, 61) * 0.75 + unit(px_hash) * 0.25;
        let t = (0.1 + 0.45 * amount) * (1.0 - 0.6 * wet);
        if n > t { return out; }
        let inner = t - n;
        let yellow = value_noise(sp / 6.0, 62) > 0.68;
        var base = srgb(vec3(146., 170., 120.));
        var rim = srgb(vec3(184., 200., 156.));
        if yellow { base = srgb(vec3(198., 168., 104.)); rim = srgb(vec3(216., 196., 140.)); }
        out.hit = true;
        out.albedo = select(base, rim, inner < 0.05);
        // Crust: thin, so a little of the rock's own tone shows through.
        out.albedo = mix(out.albedo, under, 0.2);
        return out;
    }
    if kind == 3u {
        // Mould: fuzzy pale spots, white in the middle going grey-green at
        // the edge; deeper mould is fuzzier (stray hyphae past the edge).
        let fuzz = (unit(px_hash) - 0.5) * (0.1 + 0.4 * depth);
        let n = value_noise(sp / 1.4, 71) * 0.6 + value_noise(sp / 4.0, 72) * 0.4 + fuzz;
        if n > thr { return out; }
        let inner = thr - n;
        out.hit = true;
        // Old colonies sporulate grey-green; young growth at the edge is white.
        let old = value_noise(sp / 6.0, 73) > 0.55;
        let centre = select(srgb(vec3(214., 216., 204.)), srgb(vec3(138., 156., 120.)), old);
        out.albedo = mix(srgb(vec3(180., 186., 170.)), centre, clamp(inner * 5.0, 0.0, 1.0));
        out.shade = 1.0 + 0.08 * depth;
        return out;
    }
    if kind == 4u {
        // Algae: a thin green film, darker and slick where wet.
        let n = value_noise(sp / 5.0, 81) * 0.8 + value_noise(sp / 2.0, 82) * 0.2;
        if n > thr { return out; }
        let inner = thr - n;
        let film = srgb(vec3(50., 96., 36.));
        out.hit = true;
        out.albedo = mix(under, film, clamp(0.5 + inner * 2.0, 0.5, 0.85)) * (1.0 - 0.15 * wet);
        // Slick: the odd glint, brightening and fading in its own time.
        // (On average 0.6 × 12 % × wet over the film, as before: a site in
        // two times wet, lit a quarter of its time, at most 0.6.)
        if wet > 0.4 && unit(hash4(q.x, q.y, 83, 4)) < 0.5 * wet { out.shade = 1.0 + 0.6 * twinkle(q, 83, 0.48); }
        return out;
    }
    if kind == 5u {
        // Fur: a carcass's coat. Whole, it hides the flesh; as it goes
        // (`amount` falling, and sooner at the body's edges: lib.rs
        // `cover_map`) bare flesh shows through in ragged patches until
        // only tufts are left, a torn, darker fringe round each bald spot.
        let n = value_noise(sp / 2.6, 111) * 0.6 + value_noise(sp / 1.3, 112) * 0.25 + unit(px_hash) * 0.15;
        // (The noise sits mostly in 0.3 … 0.75: the share covered follows
        // `amount`, and a whole coat, 255, covers everything.)
        var t = 0.36 + 0.45 * amount + 0.6 * pow(amount, 6.0) + (cell_r - 0.5) * 0.06;
        // The underside and lower flanks wear first.
        if face > 0 && p.y == 3 { t -= 0.05; }
        if n > t { return out; }
        let inner = t - n;
        let c = srgb(vec3<f32>(f32((coat >> 8u) & 0xffu), f32((coat >> 16u) & 0xffu), f32(coat >> 24u)));
        // Hair grain: streaks of hair, longer the longer the pile, running
        // down a flank and along the back on top (the screen's 2:1 line):
        // dark under-fur between them, pale guard-hair tips.
        let len = 1.0 + 3.0 * depth;
        var strand = vec2<i32>(q.x, i32(floor(f32(q.y) / len)));
        if face == 0 { strand = vec2<i32>(2 * q.y - q.x, i32(floor(f32(q.x) / (2.0 * len)))); }
        let gh = unit(hash4(strand.x, strand.y, 113, 0));
        let contrast = 0.5 + 0.5 * depth;
        var tone = 1.0;
        if gh < 0.3 { tone = 1.0 - 0.3 * contrast; }
        if gh > 0.78 { tone = 1.0 + 0.22 * contrast; }
        // Wet: the coat darkens and mats into clumps, dark partings
        // between them, the odd clump top shining.
        let parting = value_noise(sp / 1.8, 114);
        if parting < 0.32 * wet { tone *= 0.62; }
        out.hit = true;
        out.albedo = c * tone * (1.0 - 0.42 * wet);
        // Guard hairs catch the light more on a dry coat (tips paler, a
        // little warmer).
        if gh > 0.78 && wet < 0.5 { out.albedo = mix(out.albedo, out.albedo * vec3<f32>(1.08, 1.04, 0.96), 0.6); }
        if wet > 0.5 && parting > 0.7 && unit(px_hash >> 16u) < 0.25 * wet { out.shade = 1.22; }
        // A torn fringe at a bald patch's edge: short broken hair over the skin.
        if inner < 0.05 && amount < 0.98 { out.albedo = mix(out.albedo * 0.72, under, 0.35); }
        return out;
    }
    return out;
}

// ---------------------------------------------------------------------------
// Snow lying (WO28, view only; lib.rs `snow_here`, `SNOW_KIND`): on a
// solid's top under open sky (its top cover slot, `living.y`), and over
// the lower part of a tuft standing on the ground (`living.x` above the
// sway byte). Lit by the cell's own light, as the surface under it.
//
// Reflectance, visible: fresh dry snow 0.75–0.98, old clean snow
// 0.70–0.85, old wet or refrozen snow 0.46–0.70 (Cuffey & Paterson, The
// Physics of Glaciers, 4th ed. 2010, ch. 5, albedo table; Warren 1982,
// Rev. Geophys. 20, 67). Taken low in each range, for a lowland valley's
// snow with grit and leaf litter in it; a touch bluer than grey (ice
// absorbs a little more red). A crust is smoother and glints.
const SNOW_FRESH: vec3<f32> = vec3<f32>(0.78, 0.80, 0.83);
const SNOW_CRUST: vec3<f32> = vec3<f32>(0.60, 0.62, 0.66);
const SNOW_KIND: u32 = 6u;
// The brightest a snow pixel is drawn before the tone curve: where the
// curve gives about 95 % (a channel at 248 of 255). Over it, all three
// channels are scaled down together, so lit snow keeps its tint and its
// texture rather than clipping to flat white.
const SNOW_PEAK: f32 = 3.0;
// The share of a tuft's top pixels that catch snow on their blades, at
// whole cover (a dusting on grass reads before the ground is white). [U]
const SNOW_ON_BLADES: f32 = 0.2;

// Cells to 10 cm (lib.rs sets it from the cell size, as figures.rs does
// `K`): lengths below are metres, drawn as so many native pixels.
const SNOW_K: f32 = 1.0;
// A native pixel is a quarter of a cell's width (4 px a cell): metres to
// native pixels.
fn snow_px(m: f32) -> f32 { return m * 40.0 * SNOW_K; }
// Snow's clumps (2.5 px at 10 cm cells), its smaller patches (6 px), its
// grain (3 px) and the clumps of snow caught on blade tops (2 px).
const SNOW_CLUMP_M: f32 = 0.0625;
const SNOW_PATCH_SMALL_M: f32 = 0.15;
const SNOW_GRAIN_M: f32 = 0.075;
const SNOW_BLADES_M: f32 = 0.05;

// The same as lib.rs `snow_local`, `snow_patch`, `value_noise` and
// `snow_cover`, bit for bit in the hash (keep them together): how deep the
// snow lies over the world column `w` where its mean is `d` mm, and the
// share of a top it covers. For the far land, whose blocks carry only the
// mean depth: each pixel takes its own column's, so far land shows the
// same patches as the near cells.
const SNOW_PATCH_M: f32 = 0.6;
const SNOW_PATCH_THIN: f32 = 1.0;
const SNOW_PATCH_DEEP: f32 = 0.35;
const SNOW_PATCH_FADE_MM: f32 = 80.0;
const SNOW_FULL_MM: f32 = 50.0;
fn snow_hash(a: i32, b: i32, seed: u32) -> f32 {
    var k = (bitcast<u32>(a) * 0x9e3779b1u) ^ (bitcast<u32>(b) * 0x85ebca77u) ^ (seed * 0xc2b2ae3du);
    k = k ^ (k >> 15u); k = k * 0x2c1b3c6du; k = k ^ (k >> 12u); k = k * 0x297a2d39u; k = k ^ (k >> 15u);
    return f32(k & 0xffffu) / 65535.0;
}
fn snow_noise(p: vec2<f32>, seed: u32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    let a = vec2<i32>(i);
    let h00 = snow_hash(a.x, a.y, seed);
    let h10 = snow_hash(a.x + 1, a.y, seed);
    let h01 = snow_hash(a.x, a.y + 1, seed);
    let h11 = snow_hash(a.x + 1, a.y + 1, seed);
    let x0 = h00 + (h10 - h00) * u.x;
    let x1 = h01 + (h11 - h01) * u.x;
    return x0 + (x1 - x0) * u.y;
}
fn snow_local(d: f32, w: vec2<i32>) -> f32 {
    let m = 0.1 / SNOW_K;
    let p = vec2<f32>(f32(w.x) * m / SNOW_PATCH_M, f32(w.y) * m / SNOW_PATCH_M);
    let n = 0.7 * snow_noise(p, 0x51u) + 0.3 * snow_noise(vec2<f32>(p.x * 2.3 + 7.1, p.y * 2.3 + 3.7), 0x52u);
    let spread = clamp(1.1 - d / SNOW_PATCH_FADE_MM, SNOW_PATCH_DEEP, SNOW_PATCH_THIN);
    return d * (1.0 + spread * clamp((n - 0.5) * 2.6, -1.0, 1.0));
}
fn snow_cover(local: f32) -> f32 { return sqrt(clamp(local / SNOW_FULL_MM, 0.0, 1.0)); }

// For far grass (a coarse tuft block), the share of a column's top a near
// tuft shows as snow: its cover, times the share of that where the blades
// seen from above are buried, 1 − (1 − depth in the tuft)², as the near
// tuft's own rule, plus what the blade tops catch. Fitted against the near cells at 1, 3
// and 6 cm (tests/snow.rs `near_and_far_land_show_the_same_snow_at_the_
// hand_over`).
fn snow_grass_share(local: f32) -> f32 {
    let cover = snow_cover(local);
    let open = 1.0 - clamp(local * SNOW_K / 100.0, 0.0, 1.0);
    let shown = 1.0 - open * open;
    return cover * shown + (1.0 - cover * shown) * snow_on_blades(cover);
}

// The world column a coarse block's pixel sees on its top's plane (as
// `surface_key` finds it), kept inside the block.
fn top_column(v: VOut) -> vec2<i32> {
    let s = size_of(v.cell.w);
    let q = v.pos.xy - vec2<f32>(g.origin) - vec2<f32>(2.0);
    let z = f32(v.cell.z + s);
    let w = vec2<i32>(floor(vec2<f32>((q.y + 0.5 * q.x) / 2.0 + z, (q.y - 0.5 * q.x) / 2.0 + z)));
    return clamp(w, v.cell.xy, v.cell.xy + vec2<i32>(s - 1));
}

// Is native pixel `q` (from the origin: fixed to the world, so the pattern
// holds still as the camera pans) under snow, where `cover` (0 … 1) of the
// top is covered? Clumps of 2–6 pixels with a little of the ordered
// dither through their edges; the result is how far inside a patch (< 0:
// bare). (The noise sits mostly in 0.2 … 0.8: stretched so the share
// covered follows `cover`.)
fn snow_margin(q: vec2<i32>, cover: f32) -> f32 {
    if cover >= 1.0 { return 1.0; }
    let n = value_noise(vec2<f32>(q) / snow_px(SNOW_CLUMP_M), 131) * 0.5 + value_noise(vec2<f32>(q) / snow_px(SNOW_PATCH_SMALL_M), 132) * 0.3 + bayer(q) * 0.2;
    return cover - clamp((n - 0.5) * 1.6 + 0.5, 0.0, 1.0);
}

// A snow pixel's albedo and shade (×, about 1): a soft grain, smoother
// with a few glints on a crust, and a patch's edge a little grey (thin
// snow over the ground).
fn snow_look(q: vec2<i32>, crust: bool, margin: f32) -> vec4<f32> {
    let grain = value_noise(vec2<f32>(q) / snow_px(SNOW_GRAIN_M), 133);
    var shade = 1.0 + (grain - 0.5) * select(0.12, 0.05, crust);
    if crust && unit(hash4(q.x, q.y, 137, 0)) < 0.06 { shade *= 1.15; }
    if margin < 0.06 { shade *= 0.9; }
    return vec4<f32>(select(SNOW_FRESH, SNOW_CRUST, crust), shade);
}

// Lit snow, held under SNOW_PEAK (all channels together).
fn snow_cap(c: vec3<f32>) -> vec3<f32> {
    let m = max(max(c.r, c.g), c.b);
    if m > SNOW_PEAK { return c * (SNOW_PEAK / m); }
    return c;
}

// The share of a tuft's top pixels whose blades catch snow, at `cover`
// (lib.rs `snow_on_blades`, the same): none under about 2 cm (cover 0.63),
// SNOW_ON_BLADES × cover from about 3 cm.
fn snow_on_blades(cover: f32) -> f32 { return SNOW_ON_BLADES * cover * clamp((cover - 0.63) / 0.15, 0.0, 1.0); }

// A tuft's snow (lib.rs: marker 0xfe fresh, 0xfd crust in bits 24–31).
fn tuft_snow(v: VOut) -> bool {
    let m = v.living.x >> 24u;
    return m == 0xfeu || m == 0xfdu;
}

// A tuft's sway byte (cells from its support), with or without snow.
fn sway_cells(v: VOut) -> u32 { return select(v.living.x, v.living.x & 0xffu, tuft_snow(v)); }

// Moss cushions and mould fuzz standing proud of a top face, drawn just
// above its edge (row -1) and in its empty corners (row 0).
fn cover_bump(v: VOut, p: vec2<i32>, q: vec2<i32>) -> CoverPx {
    var out = CoverPx(false, vec3<f32>(0.0), 1.0);
    let cv = v.living.y;
    let kind = cv >> 24u;
    if !flag(v, OPEN_Z) || !(kind == 1u || kind == 3u || kind == 5u) { return out; }
    let depth = f32((cv >> 8u) & 0xffu) / 255.0;
    let wet = f32((cv >> 16u) & 0xffu) / 255.0;
    // Only plump moss (deep and wet) or deep mould stands up; a long dry
    // coat (a winter fox's) shows a ragged rim of hair, matted fur lies flat.
    var proud = select(depth, depth * (0.3 + 0.7 * wet), kind == 1u);
    if kind == 5u { proud = 0.2 + 0.6 * depth * (1.0 - 0.75 * wet); }
    if proud < 0.35 { return out; }
    // Stand on a covered pixel of the top face just below.
    let below = q + vec2<i32>(0, 1);
    let c = cover_px(cv, v.living.x, 0, vec2<i32>(p.x, p.y + 1), below, vec3<f32>(0.0), true, false, unit(hash4(v.cell.x, v.cell.y, v.cell.z, 57)));
    if !c.hit { return out; }
    let r = unit(hash4(q.x, q.y, 91, 0));
    if r > (proud - 0.35) * 1.6 { return out; }
    out.hit = true;
    out.albedo = c.albedo;
    out.shade = 1.1;
    return out;
}

// Far land lit by shares (lib.rs `far_sprite_light`): its light is the shares
// times the sky now, as fv_draw::far_light::FarLight::lit sums it (keep in
// step). `light.w` is −(1 + faces + 64 × wet + 128 × odd): faces 1 +x,
// 2 −x, 4 +y, 8 −y, 16 top, 32 porous; odd, the sun's latest trace an odd
// sweep's; light.xyz the sun's, sky's and moon's shares as sent (0 … 255,
// the square root of the share; x the sun's last three traces, latest +
// 256 × the one before + 65 536 × the one before that).
// The sun's share drawn (fv_draw::far_light::Shares::sun_drawn): the
// whole field moved together from one sweep's traces to the next.
fn far_sun(x: f32, odd: bool) -> f32 {
    let q = u32(round(x));
    let sun = f32(q & 255u) / 255.0;
    let k = u32(round(g.far.blend.y));
    if k == 0u { return sun * sun; }
    let was = f32((q >> 8u) & 255u) / 255.0;
    let older = f32((q >> 16u) & 255u) / 255.0;
    var a = was;
    var b = sun;
    if odd == (k == 2u) { a = older; b = was; }
    return mix(a * a, b * b, clamp(g.far.blend.x, 0.0, 1.0));
}
fn far_cos(d: vec3<f32>, faces: u32, k: f32) -> f32 {
    if d.z <= 0.0 { return 0.0; }
    if (faces & 32u) != 0u { return select(0.0, k, (faces & 16u) != 0u); }
    var c = 0.0;
    if (d.x > 0.0) && ((faces & 1u) != 0u) { c = c + d.x; } else if (d.x < 0.0) && ((faces & 2u) != 0u) { c = c - d.x; }
    if (d.y > 0.0) && ((faces & 4u) != 0u) { c = c + d.y; } else if (d.y < 0.0) && ((faces & 8u) != 0u) { c = c - d.y; }
    if (faces & 16u) != 0u { c = c + d.z; }
    return c;
}

fn far_lit(q: vec3<f32>, faces: u32, odd: bool) -> vec3<f32> {
    let r = q.yz / 255.0;
    let s = vec3<f32>(far_sun(q.x, odd), r * r);
    let f = g.far;
    let t = select(1.0, f.to_sun.w, (faces & 32u) != 0u);
    let bounce = f.sun.w;
    let cs = far_cos(f.to_sun.xyz, faces, f.sky.w);
    let cm = far_cos(f.to_moon.xyz, faces, f.moon.w);
    let ko = select(1.0, f.to_moon.w, (faces & 32u) != 0u);
    let l = t * (f.sun.rgb * (cs * s.x + bounce) + f.sky.rgb * ko * s.y);
    return l + t * f.moon.rgb * (cm * s.z + bounce);
}

@vertex
fn vs_sprite(@builtin(vertex_index) vi: u32, inst: Inst) -> VOut {
    var corners = array<vec2<f32>, 6>(vec2(0., 0.), vec2(1., 0.), vec2(0., 1.), vec2(1., 0.), vec2(1., 1.), vec2(0., 1.));
    let c = corners[vi];
    let x = inst.cell.x;
    let y = inst.cell.y;
    let z = inst.cell.z;
    // A block of s cells: the s-times sprite of its back top cell, so its
    // silhouette is exactly that of its s³ cells.
    let s = size_of(inst.cell.w);
    let anchor = vec2<i32>(2 * (x - y) - 2 * (s - 1), x + y - 2 * (z + s - 1)) + g.origin;
    let fs = f32(s);
    var px = vec2<f32>(anchor) + vec2<f32>(c.x * 4.0 * fs, (-8.0 + c.y * 12.0) * fs);
    // A swaying tuft may be drawn up to SWAY_MAX pixels off its place: a
    // wider quad (only then, so still frames are drawn exactly as before).
    // (Its low byte: a coarse plant block's `living.x` holds its fill above.)
    if (inst.living.x & 0xffu) != 0u {
        let m = SWAY_MAX * fs;
        px += vec2<f32>((2.0 * c.x - 1.0) * m, (2.0 * c.y - 1.0) * m);
    }
    let size = vec2<f32>(g.native_size);
    var out: VOut;
    // Nearer cells (larger x + y + z) get a larger depth; ties go to the
    // higher cell. A block takes its nearest cell's.
    let n = s - 1;
    let depth = (f32(x + y + z + 3 * n) - g.depth_off + f32(z + n) / 4096.0 + 1.0) / g.depth_div;
    out.pos = vec4<f32>(px.x / size.x * 2.0 - 1.0, 1.0 - px.y / size.y * 2.0, depth, 1.0);
    out.cell = inst.cell;
    out.anchor = anchor;
    out.albedo = inst.albedo;
    out.light = inst.light;
    // (Far land lit by shares: all the sky's.)
    out.sky_share = 1.0;
    if inst.light.w < 0.0 {
        let k = u32(round(-inst.light.w)) - 1u;
        out.light = vec4<f32>(far_lit(inst.light.xyz, k & 63u, (k & 128u) != 0u), f32((k >> 6u) & 1u));
    } else {
        let steps = floor(inst.light.w * 0.5);
        out.light.w = inst.light.w - 2.0 * steps;
        out.sky_share = steps / SKY_SHARE_STEPS;
    }
    out.glow = inst.glow;
    out.mirror = inst.mirror;
    out.living = inst.living;
    return out;
}


// Light given off as it shows: divided by the exposure, through the same
// curve as reflected light (no pixel-art steps: its flicker is the sim's).
fn shown_glow(glow: vec3<f32>) -> vec3<f32> {
    return pow(max(glow * g.inv_exposure, vec3<f32>(0.0)), vec3<f32>(g.light_curve));
}

fn flag(v: VOut, bit: i32) -> bool { return (v.cell.w & bit) != 0; }
fn pattern(v: VOut) -> i32 { return (v.cell.w >> 8) & 0xf; }
// Slope shading on natural ground's top (lib.rs `relief`, view only): a
// factor near 1 in `mirror.w` of a dry, unwatered sprite, 0 for none.
fn relief(v: VOut) -> f32 {
    if flag(v, WET) || flag(v, WATER) || v.mirror.w <= 0.0 { return 1.0; }
    return v.mirror.w;
}

// How a surface pattern changes the brightness of one pixel of a face.
// p = pixel in the sprite, face = 0/1/2.
fn pattern_shade(v: VOut, p: vec2<i32>, face: i32, h: u32) -> f32 {
    let pat = pattern(v);
    let x = v.cell.x;
    let y = v.cell.y;
    let z = v.cell.z;
    var k = 1.0;
    if pat == STONE {
        // Dressed stone: courses 2 cells (20 cm) high, blocks 3 cells long,
        // staggered course to course. Joints are dark pixels on the side faces.
        let course = z / 2;
        let bottom_row = p.y == 3 && (z % 2) == 0;
        let along = select(y, x, face == 1) + (course % 2) * 2;
        let joint_col = select(2, 0, face == 1);
        let vertical = (along % 3) == 0 && p.x == joint_col;
        if face > 0 && (bottom_row || vertical) { k = 0.62; }
        // Faint joints on top too, so outcrops read as blocks.
        if face == 0 && ((x + (y / 3)) % 3) == 0 && p.y == 1 && p.x == 0 { k = 0.8; }
    }
    if pat == WOOD && face > 0 {
        // Grain: alternate columns along the log, lighter and darker.
        k = select(0.9, 1.05, (p.x & 1) == 0);
    }
    if pat == METAL {
        // Smooth, with a highlight along the top edge.
        k = select(1.0, 1.15, face == 0 && p.y == 0);
        return k;
    }
    // Everything else: a per-pixel brightness step from the ramp.
    return k * RAMP[h & 7u];
}

// A block of grass (or leaves) standing for many cells, seen from afar:
// drawn at the screen's own pixels, as turf, not as one cell's pixels
// blown up.
fn coarse_plant(v: VOut) -> bool {
    return size_of(v.cell.w) > 1 && (pattern(v) == GRASS || pattern(v) == LEAVES);
}

// Is native pixel `a` (from the sprite's anchor) on a block's top face?
fn on_top(a: vec2<i32>, s: i32) -> bool {
    let p = sprite_px(a, s);
    return p.x >= 0 && p.x <= 3 && p.y >= 0 && p.y <= 3 && FACE[p.y * 4 + p.x] == 0;
}

// A coarse plant block's top, pixel `q` (native, from the origin): clumps
// in three tones and a few shadowed gaps (as the near turf), and its
// colour and shade.
fn turf_px(v: VOut, q: vec2<i32>) -> vec4<f32> {
    let qs = vec2<f32>(q);
    let hn = hash4(q.x, q.y, 23, 1);
    var albedo = v.albedo.rgb;
    let leaves = pattern(v) == LEAVES;
    let blob = value_noise(qs / select(3.0, 2.0, leaves), 101);
    var tone = 1.0;
    if blob < 0.4 { tone = 0.86; albedo *= vec3<f32>(0.94, 0.98, 1.06); }
    if blob > 0.62 { tone = 1.12; albedo *= vec3<f32>(1.06, 1.03, 0.9); }
    // Each clump lit on its upper side, shaded below.
    let e = value_noise((qs + vec2<f32>(0.0, 1.0)) / 3.0, 101) - value_noise((qs - vec2<f32>(0.0, 1.0)) / 3.0, 101);
    var shade = tone * (1.0 + clamp(e * 1.8, -0.14, 0.14)) * mix(1.0, RAMP[hn & 7u], 0.3);
    // Gaps between clumps, in shadow; a sparse or drought-curled sward
    // (lib.rs: its plants' mean fill and stress in `living.x`, bits 8–23,
    // marked by bits 24–31) shows more of the dark ground, as near by.
    let gap = value_noise(qs / 2.0, 103) * 0.6 + unit(hn >> 8u) * 0.4;
    var keep = select(0.8, 0.84, leaves);
    if (v.living.x >> 24u) == 0xffu {
        let fill = f32((v.living.x >> 8u) & 0xffu) / 255.0 * (1.0 - 0.3 * f32((v.living.x >> 16u) & 0xffu) / 255.0);
        keep = min(keep, 0.12 + 0.76 * fill);
    }
    if gap > keep { shade *= select(0.62, 0.4, gap > 0.84); }
    return vec4<f32>(albedo, shade);
}

fn block_colour(v: VOut) -> vec4<f32> {
    let px = sprite_px(vec2<i32>(floor(v.pos.xy)) - v.anchor, size_of(v.cell.w));
    let q = vec2<i32>(floor(v.pos.xy)) - g.origin;
    // Drawn smaller: which step, and the pixel as the top face sees it (its
    // rows counted from where the top now is).
    let shrunk = flag(v, SHRINK);
    let step = shrink_step(v.albedo.w);
    var p = px;
    if shrunk { p.y -= SHRUNK_DROP[step]; }
    // Moss cushions and mould fuzz just above a covered top face (not on
    // a smaller cell: the cover still colours its faces).
    if !shrunk && v.living.y != 0u && ((p.y == -1 && (p.x == 1 || p.x == 2)) || (p.y == 0 && (p.x == 0 || p.x == 3))) {
        let b = cover_bump(v, p, q);
        if !b.hit { discard; }
        return vec4<f32>(b.albedo * shown(v.light.rgb) * b.shade, 1.0);
    }
    // A coarse plant block: blade tips stand a pixel or two above its top
    // edge, as the near tufts' do.
    let plant = coarse_plant(v) && !shrunk && (v.living.y == 0u || (v.living.y >> 24u) == SNOW_KIND);
    if plant {
        let s = size_of(v.cell.w);
        let a = vec2<i32>(floor(v.pos.xy)) - v.anchor;
        if !on_top(a, s) && (px.y < 0 || FACE[clamp(px.y, 0, 3) * 4 + clamp(px.x, 0, 3)] < 0) {
            let hn = hash4(q.x, q.y, 29, 1);
            let one = on_top(a + vec2<i32>(0, 1), s);
            let two = !one && on_top(a + vec2<i32>(0, 2), s);
            let keep = select(select(0.0, 0.16, two), 0.42, one);
            if unit(hn) >= keep { discard; }
            let t = turf_px(v, q);
            return vec4<f32>(t.rgb * shown(v.light.rgb) * t.a * select(1.18, 1.1, two) * relief(v), 1.0);
        }
    }
    if px.y < 0 || px.y > 3 || px.x < 0 || px.x > 3 { discard; }
    var face = FACE[px.y * 4 + px.x];
    if shrunk {
        face = SHRUNK[step * 16 + px.y * 4 + px.x];
        // Side faces keep their own rows (stone courses, grain).
        if face > 0 { p = px; }
    }
    if face < 0 { discard; }
    sky_seen = select(0.5, 1.0, face == 0);
    let h = hash4(v.cell.x * 16 + p.x + p.y * 4, v.cell.y, v.cell.z, 11);
    // Almost burnt away: only a few grey flecks of ash remain.
    let left = v.albedo.w;
    if left < 0.25 && unit(h >> 8u) > left * 4.0 { discard; }

    // The cut through the ground at the edge of the world: a face on its
    // far x or y plane, facing out (a whole box's flags, or the caller's
    // world box, `g.section`, for a view drawn from parts).
    let s = size_of(v.cell.w);
    let cut = (face == 2 && (flag(v, SECTION_X) || (g.section.x > 0 && v.cell.x + s == g.section.x)))
        || (face == 1 && (flag(v, SECTION_Y) || (g.section.y > 0 && v.cell.y + s == g.section.y)));
    if flag(v, WATER) { return vec4<f32>(water_px(v, p, q, face, h), 1.0); }
    var shade = FACE_SHADE[face] * pattern_shade(v, p, face, h);
    var albedo = v.albedo.rgb;
    if plant {
        if face == 0 {
            let t = turf_px(v, q);
            albedo = t.rgb;
            shade = FACE_SHADE[0] * t.a;
        } else {
            // Its sides: the same texture at the screen's pixels.
            shade = FACE_SHADE[face] * RAMP[hash4(q.x, q.y, 31, 1) & 7u];
        }
    }
    // A gentle step in natural ground (lib.rs `gentle_step`): its riser in
    // the colour on top (`mirror.rgb`: the turf or litter on it, or its
    // own), in the turf's tones, only a little darker than the top. (A cut
    // side of the world stays a cut.)
    if face > 0 && !cut && flag(v, select(SOFT_X, SOFT_Y, face == 1)) {
        albedo = v.mirror.rgb;
        let blob = value_noise(vec2<f32>(q) / 3.0, 101);
        let tone = select(select(1.0, 1.12, blob > 0.62), 0.86, blob < 0.4);
        // (With the top's slope shading, so a slope's risers don't stand
        // out from its tops as lines.)
        shade = (1.0 - SOFT_DARK * (1.0 - FACE_SHADE[face])) * tone * mix(1.0, RAMP[h & 7u], 0.3) * relief(v);
    }
    if face == 0 && flag(v, TOP_AO) { shade *= 0.88; }
    if face == 0 && !flag(v, TOP_AO) && flag(v, LEDGE) && p.y == 0 { shade *= 1.08; }
    // Snow lying on the top (and over a gentle step's riser, as the turf
    // is: so a snowy slope doesn't show its steps as lines of soil).
    let snow_top = (v.living.y >> 24u) == SNOW_KIND;
    var snowy = false;
    if snow_top && !flag(v, WET) && (face == 0 || (!cut && flag(v, select(SOFT_X, SOFT_Y, face == 1)))) {
        // (Far land, bit 17: the mean depth, mm, in bits 0–15, and each
        // pixel its own column's cover.)
        var cover = f32(v.living.y & 0xffu) / 255.0;
        if ((v.living.y >> 17u) & 1u) != 0u { cover = snow_cover(snow_local(f32(v.living.y & 0xffffu), top_column(v))); }
        let m = snow_margin(q, cover);
        if m >= 0.0 {
            let sn = snow_look(q, ((v.living.y >> 16u) & 1u) != 0u, m);
            albedo = sn.rgb;
            shade = select(1.0 - SOFT_DARK * (1.0 - FACE_SHADE[face]), FACE_SHADE[0], face == 0) * sn.a;
            if face == 0 && flag(v, TOP_AO) { shade *= 0.88; }
            snowy = true;
        }
    }
    // A cover (moss, lichen, mould, algae, fur) swaps the surface's colour for
    // its own, lit by the same light; the stone's joints and grain are
    // grown over (only the face's own shading is kept).
    let cv = select(select(v.living.w, v.living.z, face == 1), v.living.y, face == 0);
    if cv != 0u && !snowy && !(face == 0 && snow_top) {
        // The top row of a side face, or a top face's front edge: where
        // cushions roll over.
        let edge = (face > 0 && p.y == 2) || (face == 0 && flag(v, LEDGE) && p.y == 1);
        // Mortar joints and cracks (dark pixels of the stone pattern) hold
        // water and grit: moss starts there.
        let joint = pattern(v) == STONE && face > 0 && pattern_shade(v, p, face, h) < 0.75;
        let c = cover_px(cv, v.living.x, face, p, q, albedo, edge, joint, unit(hash4(v.cell.x, v.cell.y, v.cell.z, 57)));
        if c.hit {
            albedo = c.albedo;
            shade = FACE_SHADE[face] * c.shade * mix(1.0, RAMP[h & 7u], 0.4);
            if face == 0 && flag(v, TOP_AO) { shade *= 0.88; }
        }
    }
    if face == 0 { shade *= relief(v); }
    var col = albedo * shown(v.light.rgb) * shade;
    if snowy { col = snow_cap(col); }
    if face == 0 && flag(v, WET) {
        // Under water the bed's texture is softened, and the surface mirrors
        // what lies in the mirror direction (sky or a lit wall), at its
        // reflectance (both from lib.rs). Ripples gather that reflection into
        // glints that drift and fade in their own time (`glint_by`), holding
        // the same average, and tilt it toward the low sky or the high.
        // (The water's own cool tint, view only, so a puddle on pale stone
        // reads as water, not as more stone.)
        col = albedo * shown(v.light.rgb) * mix(1.0, shade, 0.3) * vec3<f32>(0.76, 0.83, 0.94);
        let glint = glint_by(q, 84, 0.0);
        col += v.mirror.w * glint * shown_mirror(v.mirror.rgb) * ripple_tint(q, v.light.w) + 0.3 * glint * NIGHT_SHEEN * moon_sheen(v) * g.look.sky_low.rgb;
        // The far shore: the meniscus along the water's back edge catches
        // the sky at a grazing angle, a pale line that outlines the puddle
        // (view only).
        let rim_x = flag(v, WET_RIM_X) && ((p.y == 0 && p.x == 1) || (p.y == 1 && p.x == 0));
        let rim_y = flag(v, WET_RIM_Y) && ((p.y == 0 && p.x == 2) || (p.y == 1 && p.x == 3));
        if rim_x || rim_y {
            col = col + 0.4 * shown_mirror(v.mirror.rgb) + 0.18 * shown(v.light.rgb) * vec3<f32>(0.85, 0.92, 1.0);
        }
    }
    // Glowing embers: brighter in the cracks (a fixed pattern, averaging 1).
    // How bright they are, and how it flickers, is the simulation's: the
    // glow is what this cell emitted this tick.
    let crack = unit(hash4(v.cell.x * 16 + p.x + p.y * 4, v.cell.y, v.cell.z, 5));
    col += shown_glow(v.glow.rgb * (0.25 + 2.25 * crack * crack));
    // The sim's light never reaches inside the earth, so a cut would be a
    // black slab: show it as a geological section instead (view only), the
    // layers in their own colours at a dim, neutral daylight, a step darker
    // each 1.6 m below the lowest ground seen, dimmer at night. Only lifts:
    // a cut the sim lights brighter keeps its light.
    if cut {
        let below = max(g.look.hazep.z - f32(v.cell.z + s), 0.0);
        let deep = max(pow(0.9, floor(below / 16.0)), 0.6);
        // (Night from the sky, when known, too: under an even moonlight the
        // day-ness `g.day` guesses from the light reads as day.)
        let day = max(min(g.day, 1.0 - g.look.nightp.x), 0.15);
        col = max(col, albedo * shade * SECTION_FILL * deep * day);
    }
    return vec4<f32>(col, 1.0);
}

// How much of the moonlit night sky a still water surface shows (0 … 1,
// view only): by moonlight the mirrored sky's light is next to nothing,
// yet the eye still sees the sky in the water. Only for an eye adapted to
// the night (none by day, nor by a fire), as bright as the moon is (none
// on a moonless night), and only where the surface mirrors the sky, not a
// bank, an overhang or a cave's roof (light.w, from lib.rs).
// How much of the low night sky's colour the sheen shows (see `water_px`):
// 0.18 since the ripples tilt the mirror toward the darker high night sky
// (a moonlit pond averaged over its glints, 21.6, fell under its floor).
const NIGHT_SHEEN: f32 = 0.18;
fn moon_sheen(v: VOut) -> f32 {
    let lk = g.look;
    return lk.nightp.x * (1.0 - 0.5 * lk.nightp.y) * lk.nightp.w * v.light.w;
}

// Standing water (a pond): the surface at the water's level, and its sides
// where the box cuts it. Flat tones and dither, view only (lib.rs
// `water_column` gives the colours):
// - the bed shows through as a dither of its own (darkened, tinted)
//   colour among the water's, as many pixels as light gets back up from it
//   (glow.w), so the shallows show their floor and deep water doesn't;
// - the surface mirrors the sky or the bank (mirror) at Fresnel's
//   reflectance, gathered by ripples into glints and short bright streaks
//   that drift with time;
// - the far shore gets the puddle's pale meniscus line;
// - a side darkens a step per cell below the surface, with a pale line
//   where the surface meets it.
fn water_px(v: VOut, p: vec2<i32>, q: vec2<i32>, face: i32, h: u32) -> vec3<f32> {
    let lit = shown(v.light.rgb);
    if face == 0 {
        if !flag(v, OPEN_Z) { discard; }
        let bed = bayer(q) < v.glow.w;
        var col = select(v.albedo.rgb, v.glow.rgb * RAMP[h & 7u], bed) * lit;
        let sky = shown_mirror(v.mirror.rgb) * ripple_tint(q, v.light.w);
        // (Glints drifting and fading in their own time, `glint_by`: on
        // average as a pixel in twelve at three times did.)
        let glint = glint_by(q, 85, 1.0 / 6.0);
        col += v.mirror.w * glint * sky;
        // By moonlight the mirrored sky's light is next to nothing, and the
        // pond would go black: the eye still sees the night sky in it (see
        // `moon_sheen`), a faint sheen of the sky's colour low down.
        // (A tenth or so of the sky low down: the night sky itself is drawn
        // as the eye sees it, brighter than the moonlit grass, and water
        // mirrors only a few per cent of it.)
        let night = moon_sheen(v);
        let sheen = NIGHT_SHEEN * night * g.look.sky_low.rgb;
        col += 0.3 * glint * sheen;
        // Streaks: two pixels of a row catching the sky together, a few per
        // cell's worth of surface, drifting and fading in their own time (a
        // little brighter by night, catching the moon): on average as 3 %
        // of them at full did.
        let ss = vec2<i32>(q.x >> 1u, q.y);
        let sites = 0.1 * stirred();
        var streak = 0.0;
        if unit(hash4(ss.x, ss.y, 77, 4)) < sites { streak = twinkle(ss, 77, GLINT_DUTY) * 0.03 / (0.5 * GLINT_DUTY * sites); }
        col = col + streak * (0.3 * sky + (0.05 + 0.15 * night) * lit + 0.8 * sheen);
        let rim_x = flag(v, WET_RIM_X) && ((p.y == 0 && p.x == 1) || (p.y == 1 && p.x == 0));
        let rim_y = flag(v, WET_RIM_Y) && ((p.y == 0 && p.x == 2) || (p.y == 1 && p.x == 3));
        if rim_x || rim_y { col = col + 0.3 * sky + 0.22 * lit * vec3<f32>(0.85, 0.92, 1.0); }
        return col;
    }
    if (face == 2 && !flag(v, OPEN_X)) || (face == 1 && !flag(v, OPEN_Y)) { discard; }
    let below = (v.cell.w >> 27) & 7;
    // (Seen from the side, light scattered in the water comes back through
    // all of it, not only from below the surface: lighter than the top.)
    var col = 1.8 * v.albedo.rgb * lit * FACE_SHADE[face] * pow(0.85, f32(below));
    // Each cell's bottom row half dithered toward the next step down, so
    // the darkening reads as layers.
    if p.y == 3 && bayer(q) < 0.5 { col *= 0.85; }
    if below == 0 && p.y == 2 { col = col + 0.25 * shown_mirror(v.mirror.rgb) + 0.12 * lit; }
    return col;
}

// How far past a thinned grass cell's blades its matted layer reaches
// (against its fill), and how dark that layer draws.
const THATCH: f32 = 1.0;
const THATCH_SHADE: f32 = 0.82;
// The share of a part-live grass cell's upper blades drawn as new shoots
// (at its `shoots`, lib.rs), and their muted March green (linear: sRGB
// 104, 138, 64). They come up in small tufts: 2 × 2 pixel blocks
// (world-anchored, so they run across cells) less one corner.
const SHOOTS: f32 = 0.35;
const SHOOT_GREEN: vec3<f32> = vec3<f32>(0.138, 0.254, 0.051);
const SHOOT_TUFT: f32 = 0.75;

// Grass and leaves: a sparse tuft of blades, so what's under it shows through.
fn tuft_colour(v: VOut) -> vec4<f32> {
    var p = sprite_px(vec2<i32>(floor(v.pos.xy)) - v.anchor, size_of(v.cell.w));
    // Snow lying over the tuft's lower part (lib.rs `snow_here`), where
    // the ground's patches say it lies; it doesn't sway. Its sides (rows
    // 2, 3) are buried up to the snow's height in the cell, blurred by a
    // world-fixed clumpy noise. Seen from above (rows −1 … 1), a pixel
    // shows a blade only where one stands above the snow: blades taper,
    // so that share falls as (1 − depth)² of the tuft's height (the tips,
    // above the cell, as the square of what's buried); a buried tip is
    // gone (the snow lies lower). Short grass goes under before tall.
    // A coarse tuft block (far land): its share drawn as snow (lib.rs
    // `block_snow`) at the screen's own pixels, by the same world-fixed
    // patches, on its faces; where it lies, the blade tips above its top
    // are under it too.
    if tuft_snow(v) && size_of(v.cell.w) > 1 {
        let qs = vec2<i32>(floor(v.pos.xy)) - g.origin;
        // (Its mean depth, mm, in bits 8–23; each pixel its column's share.)
        // As near by, where the ground's patches lie (its cover) and, of
        // that, where the blades are buried or caught snow (a second,
        // finer clumpy noise, as a near tuft's): so the far snow breaks up
        // as finely as the near does, not in larger clumps.
        let local = snow_local(f32((v.living.x >> 8u) & 0xffffu), top_column(v));
        let cover = snow_cover(local);
        let seen = snow_grass_share(local) / max(cover, 1e-3);
        let clump = value_noise(vec2<f32>(qs) / snow_px(SNOW_CLUMP_M), 143) * 0.2 + unit(hash4(qs.x, qs.y, 143, 0)) * 0.8;
        var m = snow_margin(qs, cover);
        if clamp((clump - 0.5) * 1.2 + 0.5, 0.0, 1.0) >= seen { m = -1.0; }
        // (Where it lies, the blade tips above the top and in the top's
        // empty corners are under it too: drawn, they made a checker of
        // grass squares at the blocks' corners.)
        let inside = p.x >= 0 && p.x <= 3 && p.y >= 0 && p.y <= 3 && FACE[clamp(p.y, 0, 3) * 4 + clamp(p.x, 0, 3)] >= 0;
        if m >= 0.0 && !inside { discard; }
        if m >= 0.0 {
            let sn = snow_look(qs, (v.living.x >> 24u) == 0xfdu, m);
            return vec4<f32>(snow_cap(sn.rgb * shown(v.light.rgb) * FACE_SHADE[0] * sn.a), 1.0);
        }
    } else if tuft_snow(v) && p.x >= 0 && p.x <= 3 && p.y >= -1 && p.y <= 3 {
        let over = f32((v.living.x >> 8u) & 0xffu) / 255.0;
        let qs = vec2<i32>(floor(v.pos.xy)) - g.origin;
        let m = snow_margin(qs, f32((v.living.x >> 16u) & 0xffu) / 255.0);
        let clump = value_noise(vec2<f32>(qs) / snow_px(SNOW_CLUMP_M), 139) * 0.8 + unit(hash4(qs.x, qs.y, 139, 0)) * 0.2;
        let c = clamp((clump - 0.5) * 1.6 + 0.5, 0.0, 1.0);
        var buried = f32(3 - p.y) / 4.0 + 0.5 * (clump - 0.5) < over;
        if p.y <= 1 { buried = c < 1.0 - (1.0 - over) * (1.0 - over); }
        if p.y < 0 { buried = c < over * over; }
        // And some caught on the blades' tops, in world-fixed clumps, once
        // there's about 2 cm (`snow_on_blades`).
        let cover = f32((v.living.x >> 16u) & 0xffu) / 255.0;
        let tops = clamp((value_noise(vec2<f32>(qs) / snow_px(SNOW_BLADES_M), 141) * 0.8 + unit(hash4(qs.x, qs.y, 141, 0)) * 0.2 - 0.5) * 1.6 + 0.5, 0.0, 1.0);
        let caught = p.y >= 0 && p.y <= 1 && FACE[max(p.y, 0) * 4 + p.x] >= 0 && tops < snow_on_blades(cover);
        if (buried && m >= 0.0) || caught {
            if p.y < 0 || FACE[p.y * 4 + p.x] < 0 { discard; }
            let sn = snow_look(qs, (v.living.x >> 24u) == 0xfdu, m);
            let col = snow_cap(sn.rgb * shown(v.light.rgb) * FACE_SHADE[0] * sn.a);
            return vec4<f32>(col, 1.0);
        }
    }
    // In the wind: drawn from a little upwind (rows higher up the stem move
    // more), and grass bent over by a gust shows its paler blade sides: a
    // sheen that runs across a field with the gusts.
    var sheen = 1.0;
    if sway_cells(v) != 0u {
        p -= sway_shift(v, p.y);
        if pattern(v) == GRASS { sheen = 1.0 + 0.16 * clamp(sway(v, -1).x / 2.5, 0.0, 1.0); }
    }
    if p.x < 0 || p.x > 3 || p.y < -1 || p.y > 3 { discard; }
    // A tuft block standing for many cells (a crown or tall grass seen
    // from afar): its blades and gaps at the screen's own pixels, its
    // shading running smoothly down it, not one tuft's pixels blown up.
    let s = size_of(v.cell.w);
    let qn = vec2<i32>(floor(v.pos.xy)) - g.origin;
    var h = hash4(v.cell.x * 32 + p.x + (p.y + 1) * 4, v.cell.y, v.cell.z, 23);
    if s > 1 { h = hash4(qn.x, qn.y, 23, 2); }
    let r = unit(h >> 8u);
    let leaves = pattern(v) == LEAVES;
    // How much of each row the tuft fills: blade tips above, dense on top, sparse at the sides.
    var cover = array<f32, 5>(0.22, 0.62, 0.72, 0.30, 0.18);
    if leaves { cover = array<f32, 5>(0.15, 0.85, 0.95, 0.9, 0.8); }
    // Blade tips only stand in the middle two columns.
    if p.y == -1 && (p.x == 0 || p.x == 3) { discard; }
    // (Grass: its corners are thinned with its gaps, below, so they don't
    // line up from cell to cell as dotted columns.)
    if leaves && p.y == 0 && (p.x == 0 || p.x == 3) && r > 0.5 * cover[1] { discard; }
    var keep = cover[p.y + 1];
    // Sparse (a bare crown's twigs: albedo.w is its solid against a full
    // cell's, lib.rs `shown_left`) or burnt down to almost nothing: thinner.
    keep *= min(1.0, v.albedo.w * 2.0);
    // Grass reads as turf: clumps with a few shadowed gaps, not every
    // pixel on its own. Its gaps follow a smooth noise anchored to the
    // world (so they gather into a few holes), with a little per-pixel
    // raggedness.
    var qs = vec2<f32>(v.anchor - g.origin + p);
    if s > 1 { qs = vec2<f32>(qn); }
    var gap = r;
    if !leaves {
        var turf = array<f32, 5>(0.30, 0.86, 0.88, 0.45, 0.25);
        keep = turf[p.y + 1] * min(1.0, v.albedo.w * 2.0);
        // (Thinned as the rest is: turf almost gone is a few blades, not
        // a carpet of its corners.)
        // (Twigs, thin as they grow, keep them: they are most of what
        // shows of a bare crown.)
        let grown = (v.cell.w & GROWN_THIN) != 0;
        if p.y == 0 && (p.x == 0 || p.x == 3) { keep = 0.62 * select(min(1.0, v.albedo.w * 2.0), 1.0, grown); }
        gap = value_noise(qs / 2.0, 103) * 0.6 + r * 0.4;
    }
    // On a gentle step's top (lib.rs `SOFT_X`/`SOFT_Y`): the ground drops a
    // cell under this side, where the next tuft down stands two rows lower,
    // so the base fills in (as the tufts in front would on level ground)
    // and is only a little darker, rather than showing a line of soil.
    let soft = p.y >= 2 && flag(v, select(SOFT_Y, SOFT_X, p.x >= 2));
    if soft { keep = max(keep, select(cover[2], 0.88, !leaves) * min(1.0, v.albedo.w * 2.0)); }
    if gap > keep { discard; }
    // A plant cell (lib.rs `pack_leafy`, living.y): only as full as its
    // fill (less when drought curls it), thinned in clumps that run on from
    // cell to cell (world-anchored), so a sparse crown shows the sky
    // through gaps and sparse grass shows the soil.
    // Grass: between its standing blades lies the matted layer of
    // flattened ones (more of it the fuller the turf), drawn a little
    // darker and flat, so a half-thinned meadow isn't a checker of blades
    // and dark soil; only where little is left does the soil show.
    var thatch = false;
    if (v.living.y >> 24u) == 0xffu {
        let fill = f32(v.living.y & 0xffu) / 255.0 * (1.0 - 0.3 * f32((v.living.y >> 8u) & 0xffu) / 255.0);
        let q = vec2<f32>(vec2<i32>(floor(v.pos.xy)) - g.origin);
        let n = value_noise(q / 2.5, 95) * 0.7 + unit(h >> 16u) * 0.3;
        let cut = 0.12 + 0.76 * fill;
        if fill < 1.0 && n > cut {
            if leaves || p.y < 0 || n > cut + THATCH * fill { discard; }
            thatch = true;
        }
    }
    // Tips catch the light; lower blades sit in the tuft's shade.
    var row_shade = array<f32, 5>(1.18, 1.06, 0.96, 0.80, 0.72);
    var row = row_shade[p.y + 1];
    if soft { row = row_shade[2] * (1.0 - SOFT_DARK * (1.0 - FACE_SHADE[select(1, 2, p.x >= 2)])); }
    if s > 1 {
        // Down the block a native row at a time.
        let a = vec2<i32>(floor(v.pos.xy)) - v.anchor;
        let f = f32(a.y - p.y * s) / f32(s);
        row = mix(row, row_shade[min(p.y + 2, 4)], f);
    }
    var shade = row * RAMP[h & 7u] * sheen;
    var albedo = v.albedo.rgb;
    if !leaves {
        // Turf: three greens in blobs of 2–4 pixels (the light ones a
        // little yellower, the dark ones bluer), each clump lit on its
        // upper (sunward) side and shaded below, and only a trace of
        // per-pixel speckle.
        let blob = value_noise(qs / 3.0, 101);
        var tone = 1.0;
        if blob < 0.4 { tone = 0.86; albedo *= vec3<f32>(0.94, 0.98, 1.06); }
        if blob > 0.62 { tone = 1.12; albedo *= vec3<f32>(1.06, 1.03, 0.9); }
        let e = value_noise((qs + vec2<f32>(0.0, 1.0)) / 3.0, 101) - value_noise((qs - vec2<f32>(0.0, 1.0)) / 3.0, 101);
        shade = row * tone * (1.0 + clamp(e * 1.8, -0.14, 0.14)) * mix(1.0, RAMP[h & 7u], 0.3) * sheen;
    }
    if thatch { shade = THATCH_SHADE * mix(1.0, RAMP[h & 7u], 0.15); }
    // Grass past its summer still partly alive: a few of its upper blades
    // are the new season's green shoots among the straw.
    let shoots = select(0.0, f32((v.living.y >> 16u) & 0xffu) / 255.0, (v.living.y >> 24u) == 0xffu && !leaves);
    // (Picked per 2 × 2 block of pixels, one corner of it left out, so
    // they read as small tufts, not single bright specks; as many on
    // the whole.)
    let sb = vec2<i32>(floor(vec2<f32>(qn) / 2.0));
    let sh = hash4(sb.x, sb.y, 61, 7);
    let corner = (qn.x - 2 * sb.x) + 2 * (qn.y - 2 * sb.y);
    if !thatch && p.y <= 1 && i32(sh & 3u) != corner && unit(sh >> 8u) < SHOOTS * shoots / SHOOT_TUFT {
        albedo = mix(albedo, SHOOT_GREEN, 0.85);
    }
    var col = albedo * shown(v.light.rgb) * shade * relief(v);
    // Glowing blades: a fixed pattern averaging 1, brightness from the sim.
    let ember = unit(hash4(v.cell.x * 32 + p.x, v.cell.y + p.y, v.cell.z, 9));
    col += shown_glow(v.glow.rgb * (3.0 * ember * ember));
    // A thin tuft that isn't leaves (a bare crown's twigs, under a quarter
    // of a full cell, without a plant look) takes no outline (alpha 0.5,
    // as a figure drawn without a line): every gap where the sky shows
    // through it would be drawn in the outline's dark, and the crown read
    // as a solid dark mass, not see-through twigs.
    let thin = !leaves && v.albedo.w < THIN_TUFT && (v.living.y >> 24u) != 0xffu;
    return vec4<f32>(col, select(1.0, 0.5, thin));
}

// Below this much of a full cell, a tuft that isn't leaves is drawn
// without an outline (see `tuft_colour`).
const THIN_TUFT: f32 = 0.25;

// What a block or tuft pixel writes: its colour, and (into a second
// target) the depth of the surface it shows. The depth buffer keeps one
// key per sprite (its nearest cell's back corner: what orders sprites
// among themselves), but a block's faces run from that key to 2 cells
// nearer (3 for each cell more of a coarse block), so a figure tested
// only against it shows through a face it is just behind. Figures test
// against the surface's own depth as well (figures.wgsl).
struct SpriteOut {
    @location(0) colour: vec4<f32>,
    @location(1) surface: vec4<f32>,
};

// The surface depth (0 … 1) as 24-bit fixed point in three bytes of an
// RGBA8 target: renderable on every WebGL2 device, where a float target
// needs an extension. Unpacked in figures.wgsl.
fn pack_depth(d: f32) -> vec4<f32> {
    let u = u32(round(clamp(d, 0.0, 1.0) * 16777215.0));
    return vec4<f32>(f32(u & 255u), f32((u >> 8u) & 255u), f32((u >> 16u) & 255u), 255.0) / 255.0;
}

// Rows a smaller (partly gone) solid's top came down, by `shrink_step`
// (see SHRUNK): its top's height drops half a cell a row.
const SHRUNK_TOP = array<i32, 4>(1, 1, 2, 2);

// The depth key (x + y + z, as figures.wgsl's) of the point of a block
// that pixel `v.pos` shows: on the face that pixel draws (FACE), where
// its line of sight, along (1, 1, 1), meets that face's plane. The
// native pixel (px, py) sees W(s) = (a, b, 0) + s (1, 1, 1) with
// 2(a - b) = px', a + b = py' (relative to the camera, less the 2-pixel
// offset to a sprite's top vertex), so on the plane z = Z the key is
// py' + 3Z, on x = X it is 3X - 3px'/4 - py'/2, on y = Y 3Y + 3px'/4 - py'/2.
// A block of s cells shows the faces of its s³ cells' hull. Pixels above
// the sprite (cushions, blade tips) take the top's plane.
fn surface_key(v: VOut) -> f32 {
    let s = size_of(v.cell.w);
    let q = v.pos.xy - vec2<f32>(g.origin) - vec2<f32>(2.0);
    let front = vec3<f32>(v.cell.xyz + vec3<i32>(s));
    let px = sprite_px(vec2<i32>(floor(v.pos.xy)) - v.anchor, s);
    var face = 0;
    var top = front.z;
    if px.x >= 0 && px.x <= 3 && px.y >= 0 && px.y <= 3 {
        face = FACE[px.y * 4 + px.x];
        if flag(v, SHRINK) {
            let step = shrink_step(v.albedo.w);
            face = SHRUNK[step * 16 + px.y * 4 + px.x];
            top -= 0.5 * f32(SHRUNK_TOP[step]);
        }
    }
    if face == 1 { return 3.0 * front.y + 0.75 * q.x - 0.5 * q.y; }
    if face == 2 { return 3.0 * front.x - 0.75 * q.x - 0.5 * q.y; }
    return q.y + 3.0 * top;
}

@fragment
fn fs_block(v: VOut) -> SpriteOut {
    var out: SpriteOut;
    fire_near = f32((v.cell.w >> FIRE_NEAR_SHIFT) & 15) / 15.0;
    sky_share = v.sky_share;
    out.colour = block_colour(v);
    let key = surface_key(v);
    out.colour = vec4<f32>(hazed(out.colour.rgb, key, f32(v.cell.z + size_of(v.cell.w))), out.colour.a);
    out.surface = pack_depth((key - g.depth_off) / g.depth_div);
    return out;
}

// A tuft's blades stand somewhere in its cell: they keep the sprite's key.
@fragment
fn fs_tuft(v: VOut) -> SpriteOut {
    var out: SpriteOut;
    fire_near = f32((v.cell.w >> FIRE_NEAR_SHIFT) & 15) / 15.0;
    sky_share = v.sky_share;
    out.colour = tuft_colour(v);
    let c = vec3<f32>(v.cell.xyz) + vec3<f32>(0.5 * f32(size_of(v.cell.w)));
    out.colour = vec4<f32>(hazed(out.colour.rgb, c.x + c.y + c.z, c.z), out.colour.a);
    out.surface = pack_depth(v.pos.z);
    return out;
}

// ---------------------------------------------------------------------------
// Twigs and branches of living trees (WO28, view only; lib.rs
// `twig_sprites`). Each sprite is half a stick: from its cell's middle
// toward a neighbour (`living.x`: the offset + 1 in 2 bits each of x, y, z;
// all 1 for a dot), to halfway, the pixel halfway drawn by the half that
// says so (`living.y`). `albedo.w` is how wide the wood is, pixels.
//
// The line runs between cells' middles on screen, each the pixel at its
// sprite's anchor + (1, 1), so both halves pick the same pixels and the
// pattern is the world's (from the origin): it doesn't crawl as the camera
// pans. Every pixel along it is drawn; thinner than a pixel, it is laid
// over what is behind it as much as it covers (a few steps of 1/4, at
// least one), so a thin twig is a faint unbroken line.
//
// Drawn after the blocks, tufts and figures, blended, depth tested but not
// written, at half a cell farther than its cell: that cell's own leaves
// (at its depth) and anything nearer still cover it, and whatever is
// behind it is already drawn to blend over (nothing behind is cut out).

@vertex
fn vs_twig(@builtin(vertex_index) vi: u32, inst: Inst) -> VOut {
    var corners = array<vec2<f32>, 6>(vec2(0., 0.), vec2(1., 0.), vec2(0., 1.), vec2(1., 0.), vec2(1., 1.), vec2(0., 1.));
    let c = corners[vi];
    let x = inst.cell.x;
    let y = inst.cell.y;
    let z = inst.cell.z;
    let anchor = vec2<i32>(2 * (x - y), x + y - 2 * z) + g.origin;
    // Half a stick reaches 2 pixels from the middle at most, a wide one
    // half its width more.
    let m = 3.0 + ceil(0.5 * max(inst.albedo.w, 1.0));
    let px = vec2<f32>(anchor) + vec2<f32>(1.0 - m) + c * (2.0 * m + 1.0);
    let size = vec2<f32>(g.native_size);
    var out: VOut;
    // Half a cell behind its cell's sprite (vs_sprite), in front of the
    // cells behind that.
    let depth = (f32(x + y + z) - 0.5 - g.depth_off + f32(z) / 4096.0 + 1.0) / g.depth_div;
    out.pos = vec4<f32>(px.x / size.x * 2.0 - 1.0, 1.0 - px.y / size.y * 2.0, depth, 1.0);
    out.cell = inst.cell;
    out.anchor = anchor;
    out.albedo = inst.albedo;
    out.light = inst.light;
    let steps = floor(max(inst.light.w, 0.0) * 0.5);
    out.light.w = max(inst.light.w, 0.0) - 2.0 * steps;
    out.sky_share = steps / SKY_SHARE_STEPS;
    out.glow = inst.glow;
    out.mirror = inst.mirror;
    out.living = inst.living;
    return out;
}

// Below a pixel wide, how much of what is behind a stick's pixels it
// covers: its width, in steps of this, never less than one.
const TWIG_STEP: f32 = 0.25;

fn twig_colour(v: VOut) -> vec4<f32> {
    let q = vec2<i32>(floor(v.pos.xy)) - g.origin;
    let a = v.anchor - g.origin + vec2<i32>(1, 1);
    let o = vec3<i32>(i32(v.living.x & 3u), i32((v.living.x >> 2u) & 3u), i32((v.living.x >> 4u) & 3u)) - vec3<i32>(1);
    let d = vec2<i32>(2 * (o.x - o.y), o.x + o.y - 2 * o.z);
    let wide = max(v.albedo.w, 1.0);
    // How far along (0 at this cell's middle, 1 at the other's) and how
    // far off the line, pixels, across its main direction.
    var t = 0.0;
    var off = 0.0;
    if d.x == 0 && d.y == 0 {
        // A dot: along the line of sight, or a lone piece of thick wood.
        off = length(vec2<f32>(q - a));
        if off > 0.5 * wide { discard; }
    } else {
        if abs(d.x) >= abs(d.y) {
            t = f32(q.x - a.x) / f32(d.x);
            off = f32(q.y - a.y) - t * f32(d.y);
        } else {
            t = f32(q.y - a.y) / f32(d.y);
            off = f32(q.x - a.x) - t * f32(d.x);
        }
        if t < 0.0 || t > 0.5 { discard; }
        if t == 0.5 && v.living.y == 0u { discard; }
        if off < -0.5 * wide || off >= 0.5 * wide { discard; }
    }
    let cover = clamp(round(v.albedo.w / TWIG_STEP) * TWIG_STEP, TWIG_STEP, 1.0);
    // Bark, lit by its cell's light as a cell's faces are (between a top's
    // and a side's shading: it is round), a little rough.
    let shade = 0.85 * mix(1.0, RAMP[hash4(q.x, q.y, 37, 0) & 7u], 0.3);
    let col = v.albedo.rgb * shown(v.light.rgb) * shade;
    // (Blended over what is behind it. Its alpha marks the pixel as drawn,
    // the greater of its cover and what was there: in front of the sky,
    // 0.25 … 0.5 takes no outline, as a thin tuft; a branch a pixel wide
    // or more, 0.75 … 1, is outlined like solid wood.)
    return vec4<f32>(col, cover);
}

@fragment
fn fs_twig(v: VOut) -> @location(0) vec4<f32> {
    fire_near = f32((v.cell.w >> FIRE_NEAR_SHIFT) & 15) / 15.0;
    sky_share = v.sky_share;
    let col = twig_colour(v);
    let c = vec3<f32>(v.cell.xyz) + vec3<f32>(0.5);
    return vec4<f32>(hazed(col.rgb, c.x + c.y + c.z, c.z), col.a);
}

// Smoke: soot (dark) and mist (white) in one cell, as a translucent cube lit by
// the light in that cell. `albedo.w` is the optical depth through the cell.
@fragment
fn fs_smoke(v: VOut) -> @location(0) vec4<f32> {
    let p = sprite_px(vec2<i32>(floor(v.pos.xy)) - v.anchor, size_of(v.cell.w));
    if p.y < 0 || p.y > 3 || p.x < 0 || p.x > 3 { discard; }
    if FACE[p.y * 4 + p.x] < 0 { discard; }
    // Clumpy texture drifting upward, set against the world (from the
    // origin) so it flows across cells and stays put when the camera pans.
    let s = vec2<f32>(floor(v.pos.xy) - vec2<f32>(g.origin)) + vec2<f32>(0.0, f32(g.tick) * 0.35);
    let n = value_noise(s / 5.0, 3) * 0.65 + value_noise(s / 2.0, 4) * 0.35;
    let tau = v.albedo.w * (0.2 + 1.6 * n);
    var a = 1.0 - exp(-tau);
    // Pixel art: opacity in a few steps, dithered against the world (from
    // the origin), so the pattern moves with the smoke when the camera pans.
    a = clamp(floor(a * 6.0 + bayer(vec2<i32>(floor(v.pos.xy)) - g.origin)) / 6.0, 0.0, 0.75);
    if a <= 0.0 { discard; }
    let col = v.albedo.rgb * shown(v.light.rgb) * (0.9 + 0.2 * n);
    return vec4<f32>(col, a);
}

// Flames: hot gas giving off light. Drawn additively as tongues that rise from
// the cell, into the flames image (summed linearly, put through the light
// curve at the end). The tongues' shape moves (a view choice) but their
// brightness is the light the simulation's flame sent out from this cell
// this tick, so the flame and what it lights flicker together.
@fragment
fn fs_flame(v: VOut) -> @location(0) vec4<f32> {
    let p = sprite_px(vec2<i32>(floor(v.pos.xy)) - v.anchor, size_of(v.cell.w));
    if p.x < 0 || p.x > 3 || p.y > 3 { discard; }
    let sp = vec2<f32>(floor(v.pos.xy) - vec2<f32>(g.origin));
    // Tongues: noise stretched upright and scrolling up fast.
    let n = value_noise(vec2<f32>(sp.x / 1.5, (sp.y + f32(g.tick) * 2.0) / 4.0), 7);
    // Height above the sprite's bottom, 0 … 11; flames thin out with height.
    let up = f32(3 - p.y);
    // How tall this cell's flames reach grows with how bright it is.
    let reach = clamp(2.0 + 2.5 * log2(1.0 + v.glow.w), 2.0, 11.0);
    let f = n - up / reach;
    if f < 0.05 { discard; }
    let w = clamp(f * 2.2, 0.0, 1.6);
    // By night: the sim's glow in a flame's thin edge is a few one-band
    // packets, and can come out bluer than green (red and blue: rose over
    // the firelit ground); it shows no bluer than half its green, as a wood
    // fire's light is. By day (nightness 0) as the sim gave it.
    let glow = vec3<f32>(v.glow.r, v.glow.g, mix(v.glow.b, min(v.glow.b, 0.5 * v.glow.g), g.look.nightp.x));
    return vec4<f32>(glow * g.inv_exposure * w, 0.0);
}

// The sky behind the world, drawn first into the native image (alpha 0:
// nothing of the world here): zenith to horizon down the screen in a few
// dithered bands, the sun's glow low on its side, and below the horizon
// the haze. Screen space, from the sun's height (lib.rs `Look`).
@fragment
fn fs_sky(@builtin(position) pos: vec4<f32>) -> SpriteOut {
    let p = vec2<i32>(floor(pos.xy));
    let lk = g.look;
    let n = vec2<f32>(g.native_size);
    let v = clamp((f32(p.y) + 0.5) / n.y, 0.0, 1.0);
    let u = (f32(p.x) + 0.5) / n.x * 2.0 - 1.0;
    let b = bayer(p);
    // The horizon sits 60 % of the way down.
    let h = clamp(v / 0.6, 0.0, 1.0);
    let hq = clamp(floor(h * 7.0 + 0.5 + (b - 0.5) * 0.5) / 7.0, 0.0, 1.0);
    var col = mix(lk.sky_top.rgb, lk.sky_low.rgb, pow(hq, 1.3));
    if v > 0.6 {
        col = mix(lk.sky_low.rgb, lk.haze.rgb, clamp(floor((v - 0.6) * 12.0 + b) / 4.0, 0.0, 1.0));
    } else {
        let d = u - lk.sky_top.w;
        let gl = lk.sky_low.w * exp(-d * d * 2.5) * hq * hq;
        col += lk.glow.rgb * (floor(gl * 4.0 + 0.5 + (b - 0.5) * 0.5) / 4.0);
    }
    var out: SpriteOut;
    out.colour = vec4<f32>(col, 0.0);
    out.surface = vec4<f32>(0.0);
    return out;
}

// ---------------------------------------------------------------------------
// Final pass: scale the native image up, tone-map, outline, encode.

@group(0) @binding(1) var native: texture_2d<f32>;
// Flames' light, linear (see fs_flame).
@group(0) @binding(2) var flames: texture_2d<f32>;

// What a native pixel shows before the filmic curve: the sprites, plus the
// flames' summed light through the light curve.
fn scene_at(q: vec2<i32>) -> vec3<f32> {
    let f = max(textureLoad(flames, q, 0).rgb, vec3<f32>(0.0));
    return max(textureLoad(native, q, 0).rgb, vec3<f32>(0.0)) + pow(f, vec3<f32>(g.light_curve));
}

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    var pts = array<vec2<f32>, 3>(vec2(-1., -1.), vec2(3., -1.), vec2(-1., 3.));
    return vec4<f32>(pts[vi], 0.0, 1.0);
}

// Filmic tone curve (the ACES fit of Narkowicz 2015), per channel: a toe that
// keeps the darks dark, near-linear midtones, and a long shoulder, so a lit
// surface at the exposure shows bright but not white, and the fire, many
// times brighter, rolls off to yellow-white without the rest losing shape.
fn aces(x: vec3<f32>) -> vec3<f32> {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
}

// By night, the curve per channel squashed a firelit highlight's channels
// together as they neared the top: a campfire and the ground round it, a
// few to a hundred times the exposure, showed paper-white. Above HUE_FROM
// the brightest channel alone goes through the curve, and the colour is
// the one the curve per channel gave at HUE_FROM, eased toward white as
// the light climbs: each channel by k ^ (1 + HUE_RANK (1 − its share)), so
// a larger share eases sooner (orange goes to pale warm yellow, then
// cream, never quite white) and no channel overtakes another. And where
// red leads and green is over blue (firelight, and red bloom over cool
// moonlit ground at a pool's edge), green is kept to at least HUE_WARM of
// the way from blue to red as shown (a hue of 36°), so the highlight goes
// orange-yellow, not peach: bright red-orange shifts toward yellow, as it
// does to the eye. Every channel only rises as the light does, and at
// HUE_FROM it all meets the curve per channel exactly. By day (nightness
// 0) nothing changes.
const HUE_FROM: f32 = 1.0;
// The easing reaches HUE_MOST over HUE_STOPS stops above HUE_FROM.
const HUE_STOPS: f32 = 6.0;
const HUE_MOST: f32 = 0.85;
const HUE_RANK: f32 = 2.0;
// The warm floor, as a share of red over blue in sRGB-like terms (about
// gamma 2.2), in full HUE_WARM_STOPS stops above HUE_FROM; it applies as
// far as green is over blue, fully from HUE_WARM_GAP of the share.
const HUE_WARM: f32 = 0.6;
const HUE_WARM_STOPS: f32 = 2.0;
const HUE_WARM_GAP: f32 = 0.05;
const HUE_GAMMA: f32 = 2.2;

fn tonemap(c: vec3<f32>) -> vec3<f32> {
    let x = c * 0.9;
    let per_channel = aces(x);
    let night = g.look.nightp.x;
    let m = max(max(x.r, x.g), x.b);
    if night <= 0.0 || m <= HUE_FROM { return per_channel; }
    let start = aces(x * (HUE_FROM / m)) / aces(vec3<f32>(HUE_FROM)).r;
    let up = log2(m / HUE_FROM);
    let k = max(HUE_MOST * smoothstep(0.0, 1.0, up / HUE_STOPS), 1e-6);
    let eased = mix(start, vec3<f32>(1.0), pow(vec3<f32>(k), vec3<f32>(1.0) + HUE_RANK * (vec3<f32>(1.0) - start)));
    var held = aces(vec3<f32>(m)).r * eased;
    let shown = pow(held, vec3<f32>(1.0 / HUE_GAMMA));
    // (Green over blue in the light itself: the curve's toe, in `start`,
    // narrows the gap, so a flame's edge, red with a little blue, reads
    // there as rose.)
    let q = smoothstep(0.0, 1.0, up / HUE_WARM_STOPS) * clamp((x.g - x.b) / (m * HUE_WARM_GAP), 0.0, 1.0);
    held.g = max(held.g, q * pow(max(shown.b + HUE_WARM * (shown.r - shown.b), 0.0), HUE_GAMMA));
    return mix(per_channel, held, night);
}

// Bloom: light far above the exposure spills into the pixels around it, as
// it does in an eye or a lens (view only). Only what is over BLOOM_FROM
// spreads, with a Gaussian of BLOOM_RADIUS native pixels. The Gaussian is
// separable, so it runs as two 11-tap blurs at native size (across into
// one image, then down into another) before the final pass, which reads
// the result once per native pixel: its cost no longer grows with the
// upscale. Taps off the image count as dark, as before.
const BLOOM_FROM: f32 = 1.5;
const BLOOM_RADIUS: i32 = 5;
const BLOOM_STRENGTH: f32 = 0.12;
// The blur's input: the across-blur for the down-blur, the finished bloom
// for the final pass.
@group(0) @binding(3) var bloom_in: texture_2d<f32>;

fn bloom_w(d: i32) -> f32 {
    return exp(-f32(d * d) / (0.5 * f32(BLOOM_RADIUS * BLOOM_RADIUS)));
}

// The 1D weights' sum; the 2D kernel's is its square.
fn bloom_weight() -> f32 {
    var weight = 0.0;
    for (var d = -BLOOM_RADIUS; d <= BLOOM_RADIUS; d += 1) { weight += bloom_w(d); }
    return weight;
}

// What spreads as bloom: the scene, less the sky behind the world (its
// dawn and dusk glow is bright enough to pass BLOOM_FROM and would bleed
// over the world's edges); flames in front of the sky still bloom.
fn bloom_source(q: vec2<i32>) -> vec3<f32> {
    let c = textureLoad(native, q, 0);
    let f = max(textureLoad(flames, q, 0).rgb, vec3<f32>(0.0));
    return select(vec3<f32>(0.0), max(c.rgb, vec3<f32>(0.0)), c.a >= 0.5) + pow(f, vec3<f32>(g.light_curve));
}

@fragment
fn fs_bloom_across(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(pos.xy));
    let s = vec2<i32>(g.native_size);
    var sum = vec3<f32>(0.0);
    for (var dx = -BLOOM_RADIUS; dx <= BLOOM_RADIUS; dx += 1) {
        let q = p + vec2<i32>(dx, 0);
        if q.x < 0 || q.x >= s.x { continue; }
        sum += bloom_w(dx) * max(bloom_source(q) - vec3<f32>(BLOOM_FROM), vec3<f32>(0.0));
    }
    // Normalised here, so the image between the passes stays small.
    return vec4<f32>(sum / bloom_weight(), 0.0);
}

@fragment
fn fs_bloom_down(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(pos.xy));
    let s = vec2<i32>(g.native_size);
    var sum = vec3<f32>(0.0);
    for (var dy = -BLOOM_RADIUS; dy <= BLOOM_RADIUS; dy += 1) {
        let q = p + vec2<i32>(0, dy);
        if q.y < 0 || q.y >= s.y { continue; }
        sum += bloom_w(dy) * textureLoad(bloom_in, q, 0).rgb;
    }
    return vec4<f32>(sum / bloom_weight() * BLOOM_STRENGTH, 0.0);
}

fn bloom(p: vec2<i32>) -> vec3<f32> {
    return textureLoad(bloom_in, p, 0).rgb;
}

fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn coverage(p: vec2<i32>) -> f32 {
    let s = vec2<i32>(g.native_size);
    if p.x < 0 || p.y < 0 || p.x >= s.x || p.y >= s.y { return 0.0; }
    return textureLoad(native, p, 0).a;
}

@fragment
fn fs_composite(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(pos.xy)) / i32(g.scale);
    let c = textureLoad(native, p, 0);
    var rgb = tonemap(scene_at(p) + bloom(p));
    // A dark outline where the world meets the backdrop (alpha 1 = solid;
    // 0.5 = a figure drawn without a line, which takes none; 0.25 a faint
    // twig over the sky, which neither takes nor makes one).
    let edge = c.a < 0.25 && max(max(coverage(p + vec2(1, 0)), coverage(p - vec2(1, 0))),
                                max(coverage(p + vec2(0, 1)), coverage(p - vec2(0, 1)))) > 0.5;
    if edge { rgb = g.outline.rgb; }
    if g.encode_srgb == 1u { rgb = to_srgb(rgb); }
    return vec4<f32>(rgb, 1.0);
}
