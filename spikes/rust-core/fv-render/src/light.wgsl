// Shared by shader.wgsl and figures.wgsl (lib.rs puts this file in front of
// each): the globals, and light as it shows, so the cells and the living
// figures are lit and coloured by one definition.
//
// The light pass (view only; lib.rs `Look`, from the sim's `Sky`):
// - brightness is the sim's light through the exposure, the tone curve and
//   the pixel-art steps, exactly as without it;
// - colour comes from one warm–cool axis: the share of the light that is
//   the sun's (above what the sky alone gives a face) takes the sun's
//   colour for its height, the rest the sky's; what the sim's light holds
//   beyond that (firelight's warmth) is kept. Its green–magenta tint is
//   dropped: in dim, sky-lit cells it is the Monte Carlo noise of a few
//   one-band packets (the purple-green mottling on shaded stone);
// - by night, dim light slides toward the eye's blue and is lifted (a
//   dark-adapted eye), while the firelit middle keeps its exposure;
// - haze grows with distance behind the camera's centre, in metres, and a
//   low mist lies on the ground about sunrise and sunset.

struct Look {
    // The sun's colour (luminance 1); w = share of the sim's own
    // warm/cool kept (firelight).
    key: vec4<f32>,
    // The shade's (skylight's) colour; w = the visible skylight on a top
    // face, W/m² summed over the bands (the sun share's yardstick).
    amb: vec4<f32>,
    // The sky behind the world, pre-tonemap linear: zenith (w = the sun's
    // place across the screen, -1 … 1) and horizon (w = its glow's strength).
    sky_top: vec4<f32>,
    sky_low: vec4<f32>,
    // The sun's glow colour; w = the low mist's strength (0 … 1).
    glow: vec4<f32>,
    // Haze colour (pre-tonemap linear); w = the most haze there can be.
    haze: vec4<f32>,
    // x = the camera centre's depth key (x + y + z, cells), y = haze
    // optical depth per cell of key behind it, z = the ground's height
    // the mist lies on (cells), w = the mist's thickness (cells).
    hazep: vec4<f32>,
    // The eye's night blue (luminance 1); w = log10 of the light (W/m²)
    // below which it sets in.
    night: vec4<f32>,
    // x = how much it is night (0 … 1, from the sky), y = the
    // dark-adapted lift (0 … 2, none when the exposure is a night's),
    // z = how much colour night vision takes out of a surface, w = the
    // moon's light (0 … 1 at full moon).
    nightp: vec4<f32>,
    // x = the tone curve below the exposure: the renderer's own, or
    // flatter for an eye adapted to the night (lib.rs `Exposure::adapt`);
    // y = 1 when so adapted (firelight then keeps its colour).
    adapt: vec4<f32>,
};

// The sky's light on far land lit by shares (fv_draw::far_light::FarLight::gpu,
// from the sim's `Sky`; shader.wgsl `far_lit`).
struct Far {
    // Sunlight on a face square to it, W/m² per band; w = the light bounced round about, as a share.
    sun: vec4<f32>,
    // Toward the sun (unit); w = how much more a tuft catches.
    to_sun: vec4<f32>,
    // Skylight an open top catches, W/m² per band.
    sky: vec4<f32>,
    // Moonlight (and the twilight) on a face square to it; toward the moon.
    moon: vec4<f32>,
    to_moon: vec4<f32>,
    // How the sun's shares are drawn (FarLight::blend): x the weight, y 0
    // (the latest trace), 1 or 2 (a sweep even or odd under way).
    blend: vec4<f32>,
};

struct Globals {
    // Camera offset added to every sprite anchor, in native pixels.
    origin: vec2<i32>,
    // Size of the native image.
    native_size: vec2<u32>,
    // Size of the output image and the pixel scale between the two.
    out_size: vec2<u32>,
    scale: u32,
    tick: u32,
    // 1 / exposure (W/m² that shows as "full brightness").
    inv_exposure: f32,
    // 0 at night … 1 in daylight.
    day: f32,
    // Divides the depth key into 0..1.
    depth_div: f32,
    // 1 = the output is a plain unorm texture, so encode sRGB here.
    encode_srgb: u32,
    outline: vec4<f32>,
    // Tone curve on light: shows (light / exposure) ^ curve. Below 1 it lifts
    // shadows and tames highlights, like a photographer's grade.
    light_curve: f32,
    // Subtracted from the depth key first (a view whose blocks reach
    // below the dense cells' corner).
    depth_off: f32,
    // The world's far x and y edges in the drawn view's cells (0: none):
    // a face on either plane, facing out, is a cut through the ground.
    section: vec2<i32>,
    // Wind for swaying foliage (WO28): x, y in m/s, gust 0..1, and the time
    // in seconds its waves run on. All 0: nothing sways.
    wind: vec4<f32>,
    look: Look,
    far: Far,
};

@group(0) @binding(0) var<uniform> g: Globals;

// Brightness steps per stop (doubling) of light.
const LIGHT_STEPS: f32 = 3.0;
const LUMA = vec3<f32>(0.2126, 0.7152, 0.0722);
// The warm–cool of fv-core's skylight (red 15, green 17, blue 23 of 55)
// and of its 5778 K sunlight, as (red − blue) / sum.
const T_SKY: f32 = -0.145;
const T_SUN: f32 = -0.02;
// Light this much warmer than the sun's (the sim's firelight) keeps its
// colour to an eye adapted to the night.
const T_FIRE: f32 = 0.3;
// The warmest firelight shows (as `dev`): a wood fire's, about 1,900 K,
// amber; its packets are one band each, so a few red ones alone would
// show it redder than any flame (to an eye adapted to the night).
const DEV_FIRE: f32 = 0.7;

// How much of the open sky the face being drawn sees: 1 for a top face,
// about half for a side (set by the caller before `shown`).
var<private> sky_seen: f32 = 1.0;
// How far toward night vision the light `shown` last gave is (0 … 1),
// for `hazed` to take the colour out of what it lit.
var<private> night_seen: f32 = 0.0;
// How far within a fire's reach what is being drawn is, 0 … 1 (lib.rs
// `FIRE_NEAR_SHIFT`; set by the caller before `shown`): only there does
// the sim's warm light keep its colour by night.
var<private> fire_near: f32 = 0.0;
// How much of the light on what is being drawn is the night sky's (0 … 1;
// set by the caller before `shown`, from lib.rs `with_sky_share`): by a
// fire, an eye adapted to the night sees that much of it as it would with
// no fire (`look.adapt.z` times brighter), as it does looking away from
// the fire, and never darker than the fire's exposure shows it.
var<private> sky_share: f32 = 0.0;

// A colour of luminance 1 along the warm (t > 0) – cool (t < 0) axis.
fn warmth(t: f32) -> vec3<f32> {
    let c = exp(vec3<f32>(1.1, 0.25, -1.1) * t);
    return c / dot(c, LUMA);
}

// Light as it shows: divided by the exposure, through the tone curve,
// snapped to steps of 1/LIGHT_STEPS of a stop, coloured by the light pass.
fn shown(light: vec3<f32>) -> vec3<f32> {
    // By a fire, the night sky's share of the light (`sky_share`) as an
    // eye adapted to the night alone sees it, at its own exposure
    // (`look.adapt.z` times brighter) and with no fire's curve or lift, as
    // it does looking away from the fire: where that shows brighter than
    // the fire's eye shows the whole, it is what shows. Never darker, and
    // brighter the more of the light is the sky's.
    let fire_eye = shown_by(light, 1.0, 0.0);
    let boost = sky_share * g.look.adapt.z;
    if boost <= 1.0 { return fire_eye; }
    let fire_night = night_seen;
    let night_eye = shown_by(light, boost, 1.0);
    let lf = dot(fire_eye, LUMA);
    let ln = dot(night_eye, LUMA);
    if ln <= lf { night_seen = fire_night; return fire_eye; }
    // (Its colour the fire eye's where that is nearly as bright, the
    // night's once the night's eye shows it twice as bright: a warm light
    // drawn blue-grey on warm ground would show darker, not lighter.)
    let t = clamp(ln / max(lf, 1e-6) - 1.0, 0.0, 1.0);
    night_seen = mix(fire_night, night_seen, t);
    let c = mix(fire_eye / max(lf, 1e-6), night_eye / ln, t);
    return c / max(dot(c, LUMA), 1e-6) * ln;
}

// `shown`, the light seen `boost` times brighter, and by the night's own
// eye as much as `as_night` says.
fn shown_by(light: vec3<f32>, boost: f32, as_night: f32) -> vec3<f32> {
    let l3 = max(light, vec3<f32>(0.0));
    let sum = l3.r + l3.g + l3.b;
    if sum <= 0.0 { return vec3<f32>(0.0); }
    // Day and night alike: an eye adapted to firelight still sees the dim
    // ground a few metres off, compressed the way vision compresses
    // brightness (a power law, Stevens), not black.
    // An eye adapted to the night (when asked for) sees light below the
    // exposure through a flatter curve, so the moonlit surroundings of a
    // fire read; at and above the exposure nothing changes.
    let seen_at = g.inv_exposure * boost;
    let near = fire_near * (1.0 - as_night);
    let x = l3 * seen_at;
    let s = pow(x, select(vec3<f32>(g.light_curve), vec3<f32>(mix(g.look.adapt.x, g.light_curve, as_night)), x < vec3<f32>(1.0)));
    let l = dot(s, LUMA);
    if l <= 0.0 { return s; }
    // Pixel art shades in steps, not smooth ramps.
    let snapped = exp2(round(log2(l) * LIGHT_STEPS) / LIGHT_STEPS);
    let lk = g.look;
    // The sun's share: light above what the sky alone gives this face.
    let a = lk.amb.w * sky_seen;
    let k = select(1.0, smoothstep(1.15, 1.7, sum / a), a > 0.0);
    // What's left of the sim's warmth past the sun's or sky's own, kept
    // only in light beyond the sky's (firelight, the sun): in a face lit
    // by the sky alone, it is the noise of a few packets too.
    let dev = max((l3.r - l3.b) / sum - mix(T_SKY, T_SUN, k), -0.1);
    let dev_seen = min(dev, mix(dev, DEV_FIRE, lk.adapt.y * near));
    var c = mix(lk.amb.rgb, lk.key.rgb, k) * warmth(lk.key.w * k * dev_seen);
    c = c / dot(c, LUMA);
    // Night: dim light turns cool, and `hazed` takes most of the colour
    // out of the surface too, as rod vision does. An eye adapted to the
    // moon sees the moonlit world dark and nearly colourless (a quarter
    // of its hue, a faint blue-grey cast), shapes still read; one adapted
    // to a fire lifts the dim surroundings and sees them bluer (the
    // firelit middle keeps its exposure).
    let m = lk.nightp.x * clamp((lk.night.w - log2(sum) * 0.30103) / 1.3, 0.0, 1.0);
    // An eye adapted to the night (lib.rs `Exposure::adapt`) sees the
    // fire's light on the ground and on people by it in its colour, as the
    // sim made it (no redder than `DEV_FIRE`), as it sees colour in dim
    // light (Purkinje): full near the exposure, paling as it dims, and
    // night's blue-grey by a thousandth of it. Only its colour: it is
    // lifted as any dim light.
    let seen_bright = smoothstep(-3.0, -0.5, log2(sum * seen_at) * 0.30103);
    let fire_lit = lk.adapt.y * near * clamp(dev / T_FIRE, 0.0, 1.0);
    c = mix(c, vec3<f32>(1.0), fire_lit * (1.0 - seen_bright) * 0.6);
    let mc = m * (1.0 - fire_lit * seen_bright);
    night_seen = mc;
    let lift = lk.nightp.y * (1.0 - as_night);
    let fire = 0.5 * lift;
    c = mix(c, mix(lk.night.rgb, vec3<f32>(1.0), fire), mc * mix(0.5, 1.0, fire));
    c = c / dot(c, LUMA);
    let gain = 1.0 + lift * m;
    // To an eye adapted to the night the lift never takes dim light past
    // what shows at the exposure: it eases off toward full brightness
    // (l·g / (1 + l·(g − 1)): as lifted where dim, full at the exposure),
    // so firelight a metre or two out keeps its falloff instead of all
    // showing at full. Only within a fire's reach: moonlit ground far
    // from any fire is lifted as before.
    if lk.adapt.y > 0.0 && gain > 1.0 && near > 0.0 {
        return c * mix(snapped * gain, snapped * gain / (1.0 + snapped * (gain - 1.0)), near);
    }
    return snapped * c * gain;
}

// The last touches to a lit surface at depth key `key` and height `z`
// (cells): night vision's blue on what dim light lit, then haze in flat
// bands (pixel art), from the distance behind the camera's centre and the
// mist lying on low ground.
fn hazed(col_in: vec3<f32>, key: f32, z: f32) -> vec3<f32> {
    let lk = g.look;
    let col = mix(col_in, dot(col_in, LUMA) * lk.night.rgb, lk.nightp.z * night_seen);
    let far = 1.0 - exp(-max(lk.hazep.x - key, 0.0) * lk.hazep.y);
    let low = lk.glow.w * exp(-max(z - lk.hazep.z, 0.0) / lk.hazep.w);
    let f = min(lk.haze.w * far + low * (1.0 - far), 0.6);
    let fq = round(f * 16.0) / 16.0;
    if fq <= 0.0 { return col; }
    return mix(col, lk.haze.rgb, fq);
}

// Light a surface mirrors (water's sky or bank), as it shows: as `shown`,
// but the surface's night blue stays the one from the light on it.
fn shown_mirror(light: vec3<f32>) -> vec3<f32> {
    let m = night_seen;
    let c = shown(light);
    night_seen = m;
    return c;
}
