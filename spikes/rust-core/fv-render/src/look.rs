//! The light pass's look (view only): from the sim's [`Sky`], the colours
//! of the sun and the shade, the sky behind the world, the haze and the
//! night, for the shaders (light.wgsl). Brightness is untouched: the sim's
//! light, through the exposure and the tone curve, as before; only its
//! colour is graded (unless the renderer is asked to adapt to the night:
//! then the curve below the exposure flattens, see `adapted_curve`).
//! Nothing here writes to the simulation.
//!
//! The colours are art-directed keyframes by the sun's height, linear
//! between them (not physics): a warm, low sun and cool shade at dawn and
//! dusk, near-white light by day, the eye's blue by night.

use fv_core::rad::Sky;
use bytemuck::{Pod, Zeroable};

/// The pass's uniforms (light.wgsl `Look`).
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable, PartialEq)]
pub(crate) struct Look {
    key: [f32; 4],
    amb: [f32; 4],
    sky_top: [f32; 4],
    sky_low: [f32; 4],
    glow: [f32; 4],
    haze: [f32; 4],
    hazep: [f32; 4],
    night: [f32; 4],
    nightp: [f32; 4],
    adapt: [f32; 4],
}

impl Look {
    /// The sky's colour at the zenith (pre-tonemap linear).
    pub(crate) fn sky_top(&self) -> [f32; 3] { [self.sky_top[0], self.sky_top[1], self.sky_top[2]] }
    /// The tone curve below the exposure.
    pub(crate) fn dim_curve(&self) -> f32 { self.adapt[0] }
    /// The low sky's colour (before the tone curve).
    pub(crate) fn low_sky(&self) -> [f32; 3] { [self.sky_low[0], self.sky_low[1], self.sky_low[2]] }
}

/// One keyframe: the sun's height (degrees), the sun's and the shade's
/// colours, the sky's zenith, horizon and glow (sRGB as it should show),
/// the glow's strength, the haze's colour, the most haze, the distance
/// (m) over which the air thickens to it, and the low mist's strength.
struct Key { elev: f32, sun: u32, shade: u32, zenith: u32, horizon: u32, glow: u32, glow_k: f32, haze: u32, haze_k: f32, haze_m: f32, mist: f32 }

const KEYS: [Key; 6] = [
    Key { elev: -18.0, sun: 0xffffff, shade: 0x6474c0, zenith: 0x070a1c, horizon: 0x141a36, glow: 0x000000, glow_k: 0.0, haze: 0x0c1024, haze_k: 0.5, haze_m: 900.0, mist: 0.0 },
    Key { elev: -6.0, sun: 0xffffff, shade: 0x7480bc, zenith: 0x141c44, horizon: 0x40406a, glow: 0x80402c, glow_k: 0.5, haze: 0x1e2040, haze_k: 0.5, haze_m: 700.0, mist: 0.05 },
    // The low sun: warm light on stone, not paint; the shade only a
    // little cool, so grass and leaves stay green.
    Key { elev: 2.0, sun: 0xffcca6, shade: 0xa4aac8, zenith: 0x2a3466, horizon: 0xd88a5c, glow: 0xffa060, glow_k: 0.8, haze: 0x6a5a6a, haze_k: 0.5, haze_m: 500.0, mist: 0.1 },
    Key { elev: 10.0, sun: 0xffdec4, shade: 0xb4bad6, zenith: 0x3c5a8c, horizon: 0xe0b088, glow: 0xffc890, glow_k: 0.5, haze: 0x8a8088, haze_k: 0.45, haze_m: 900.0, mist: 0.04 },
    Key { elev: 30.0, sun: 0xfff2e2, shade: 0xccd6f0, zenith: 0x5480b0, horizon: 0xa8c4d4, glow: 0x000000, glow_k: 0.0, haze: 0xa8bccc, haze_k: 0.4, haze_m: 2000.0, mist: 0.0 },
    Key { elev: 90.0, sun: 0xfffaf2, shade: 0xd8e2f8, zenith: 0x4a7cb0, horizon: 0xb0cede, glow: 0x000000, glow_k: 0.0, haze: 0xb0c8d8, haze_k: 0.4, haze_m: 3000.0, mist: 0.0 },
];

/// The eye's night blue (Purkinje), and the light (log10 W/m², summed
/// bands) below which it sets in.
const NIGHT: u32 = 0x6a7488;
/// The blue the dim surroundings of a fire take, to an eye adapted to it.
const NIGHT_BY_FIRE: u32 = 0x5a6aa8;
const NIGHT_LOG10: f32 = -1.6;
/// The exposure (log10 W/m²) above which the dark-adapted lift sets in.
const LIFT_FROM_LOG10: f32 = -2.5;
/// Night adaptation (lib.rs `Exposure::adapt`): what the scene's middle
/// surface shows as at least, as a share of full brightness after night's
/// dimming and lift (a moonlit scene's middle about shows so already), and
/// the flattest the curve below the exposure may go.
const ADAPT_KEY: f32 = 0.2;
const ADAPT_MIN_CURVE: f32 = 0.2;
/// Overcast: the sky's grey (zenith, horizon), and how much of the
/// keyframes' colour is left under cloud.
const CLOUD_TOP: u32 = 0x3a4252;
const CLOUD_LOW: u32 = 0x6a7080;
const CLOUD_COLOUR: f32 = 0.3;
/// Metres per cell.
const CELL_M: f32 = 0.1;

fn lin(c: u32) -> [f32; 3] {
    [(c >> 16) & 255, (c >> 8) & 255, c & 255].map(|v| {
        let s = v as f32 / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    })
}

/// The value before the final pass's tone curve (shader.wgsl `tonemap`)
/// that shows as display-linear `y`, so sky colours show as written.
fn untone(y: f32) -> f32 {
    let t = |c: f32| { let x = c * 0.9; ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0) };
    let (mut lo, mut hi) = (0.0f32, 20.0f32);
    for _ in 0..40 { let m = 0.5 * (lo + hi); if t(m) < y { lo = m } else { hi = m } }
    0.5 * (lo + hi)
}
fn shown_as(c: u32) -> [f32; 3] { lin(c).map(untone) }
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] { std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t) }
fn luma(c: [f32; 3]) -> f32 { 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] }
/// The same hue at luminance 1.
fn unit(c: [f32; 3]) -> [f32; 3] { let l = luma(c).max(1e-6); c.map(|v| v / l) }
fn v4(c: [f32; 3], w: f32) -> [f32; 4] { [c[0], c[1], c[2], w] }

/// The sun's height (degrees) for a sky: from its direction while there's
/// any daylight; a moonlit or starlit sky, with neither sun nor skylight,
/// is deep night.
///
/// After sunset the sim's sky carries no sun, and its direction is left as
/// `Sky::NIGHT`'s, overhead: read as it stands, a twilight sky was a noon
/// one (day blue just after sunset, then black). So a sun given below the
/// horizon is used as it is (fv-showcase `weather::sky_at` gives it), as is
/// any sun given off the vertical, and a twilight with no sun given, dimmer
/// than any daylit sky (under 11 W/m²: a clear sky gives ~10 W/m² the
/// moment the sun goes), has the sun's depth read back from its strength,
/// as fv-core `twilight` makes it: whole W/m² of skylight and the rest
/// through the moon's channel from straight overhead.
pub(crate) fn sun_elevation(sky: &Sky) -> f32 {
    let d = sky.sun_dir.map(|v| v as f32);
    let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1.0);
    // `sun_dir` is the way the light travels: down is a sun overhead.
    let given = (-d[2] / n).clamp(-1.0, 1.0).asin().to_degrees();
    if given < 0.0 { return given.max(-18.0) }
    if sky.sun_w_m2 > 0 || sky.sky_w_m2 >= 11 || sky.sun_dir != Sky::NIGHT.sun_dir { return given }
    let overhead = sky.moon_dir == Sky::NIGHT.moon_dir;
    let lux = sky.sky_w_m2.max(0) as f64 * fv_core::twilight::SKY_LM_PER_W + if overhead { sky.moon_uw_m2.max(0) as f64 * 1e-6 * fv_core::twilight::OVERHEAD_LM_PER_W } else { 0.0 };
    if lux <= 0.0 { return -18.0 }
    fv_core::twilight::elevation_of(lux) as f32
}

/// How much it is night for `sky`: no sun or skylight, 1; 20 W/m² or
/// more, 0.
pub(crate) fn nightness(sky: &Sky) -> f32 {
    let daylight = (sky.sun_w_m2 + sky.sky_w_m2).max(0) as f32;
    ((20f32.log10() - (daylight + 0.01).log10()) / 2.0).clamp(0.0, 1.0)
}

/// The look for `sky`, drawn from a camera centred on `centre` (cells),
/// with the lowest ground seen at `floor_z` (cells; None: the centre's
/// height), at `exposure` (W/m², summed bands, as chosen for the frame),
/// through the tone curve `curve`. With night adaptation, `middle` is the
/// light (W/m²) on the scene's middle surface: below the exposure the curve
/// flattens until that shows at least as [`ADAPT_KEY`].
pub(crate) fn look(sky: &Sky, centre: [i32; 3], floor_z: Option<i32>, exposure: f32, curve: f32, middle: Option<f32>) -> Look {
    let elev = sun_elevation(sky);
    let i = KEYS.iter().rposition(|k| k.elev <= elev).unwrap_or(0).min(KEYS.len() - 2);
    let (a, b) = (&KEYS[i], &KEYS[i + 1]);
    let t = ((elev - a.elev) / (b.elev - a.elev)).clamp(0.0, 1.0);
    let m = |x: u32, y: u32, f: fn(u32) -> [f32; 3]| mix(f(x), f(y), t);
    let s = |x: f32, y: f32| x + (y - x) * t;
    let (mut key, mut amb) = (unit(m(a.sun, b.sun, lin)), unit(m(a.shade, b.shade, lin)));
    let (mut top, mut low) = (m(a.zenith, b.zenith, shown_as), m(a.horizon, b.horizon, shown_as));
    let mut glow_k = s(a.glow_k, b.glow_k);
    let mut haze = m(a.haze, b.haze, shown_as);
    let mut haze_m = s(a.haze_m, b.haze_m);
    // Under cloud: no sun's colour of its own, a grey sky, thicker air.
    if !sky.clear {
        let grey = |c: [f32; 3]| mix([1.0; 3], c, CLOUD_COLOUR);
        amb = unit(grey(amb));
        key = amb;
        let dim = (sky.sky_w_m2 as f32 / 120.0).clamp(0.15, 1.0);
        top = shown_as(CLOUD_TOP).map(|c| c * dim);
        low = shown_as(CLOUD_LOW).map(|c| c * dim);
        haze = mix(low, top, 0.3);
        glow_k = 0.0;
        haze_m *= 0.4;
    }
    // The sun's place across the screen: world (x, y) shows at 2(x − y),
    // and the sun lies opposite the way its light travels.
    let d = sky.sun_dir.map(|v| -(v as f32));
    let sun_x = (2.0 * (d[0] - d[1]) / (8.0f32 * (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).max(1.0)).sqrt()).clamp(-1.2, 1.2);
    // Night: how dark the sky is (no sun or skylight: 1; 20 W/m² or
    // more: 0) and, unless the eye has adapted to the dark already, the
    // dark-adapted lift on the dim surroundings.
    let nightness = nightness(sky);
    // (An eye adapted to moonlight, ~0.003 W/m², sees the moonlit ground
    // at full exposure already; one adapted to anything brighter, such as
    // a fire, gets the lift in full from ~0.01 W/m².)
    let lift = 2.0 * ((exposure.max(1e-9).log10() - LIFT_FROM_LOG10) / 0.5).clamp(0.0, 1.0);
    let key_depth = (centre[0] + centre[1] + centre[2]) as f32;
    // Depth key steps of 1 are 1/√3 cell along the line of sight.
    let per_key = CELL_M / 3f32.sqrt() / haze_m;
    Look {
        // The sim's own warmth beyond the sun's or sky's (firelight) kept whole.
        key: v4(key, 1.0),
        // The visible part (red, green, blue: 55 %) of the sky's light.
        amb: v4(amb, 0.55 * sky.sky_w_m2.max(0) as f32),
        sky_top: v4(top, sun_x),
        sky_low: v4(low, glow_k),
        glow: v4(m(a.glow, b.glow, shown_as), if sky.clear { s(a.mist, b.mist) } else { 0.0 }),
        haze: v4(haze, s(a.haze_k, b.haze_k)),
        // The mist lies on the lowest ground, half a metre thick.
        hazep: [key_depth, per_key, floor_z.unwrap_or(centre[2]) as f32, 0.5 / CELL_M],
        // Under the moon alone the world goes nearly colourless (a
        // quarter of its hue kept), a faint blue-grey; round a fire, the
        // far dark goes bluer.
        night: v4(unit(mix(lin(NIGHT), lin(NIGHT_BY_FIRE), 0.5 * lift)), NIGHT_LOG10),
        // (w: the moon's light, 0 … 1 at full moon: what a still
        // pond's sheen of the night sky goes by.)
        nightp: [nightness, lift, 0.75 - 0.075 * lift, (sky.moon_uw_m2 as f32 / 2_400.0).clamp(0.0, 1.0)],
        // (y: 1 when adapting, so the sim's firelight keeps its colour.)
        adapt: [middle.map_or(curve, |l| adapted_curve(curve, l / exposure, nightness, lift)), middle.map_or(0.0, |_| 1.0), 0.0, 0.0],
    }
}

/// The tone curve below the exposure for a scene whose middle surface gets
/// `ratio` × the exposure's light, `nightness` and `lift` as in `look`:
/// `curve`, or flatter where that would show the middle, through night's
/// dimming and lift (light.wgsl `shown`, for light deep in night vision),
/// darker than [`ADAPT_KEY`]; by day always `curve`.
fn adapted_curve(curve: f32, ratio: f32, nightness: f32, lift: f32) -> f32 {
    if !(ratio > 0.0 && ratio < 1.0) || nightness <= 0.0 { return curve }
    let night_gain = 1.0 + lift * nightness - 0.62 * nightness * (1.0 - 0.5 * lift);
    let key = (ADAPT_KEY / night_gain).min(0.99);
    let want = (key.ln() / ratio.ln()).clamp(ADAPT_MIN_CURVE, curve);
    curve + (want - curve) * nightness
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elevation_from_the_sky() {
        assert!((sun_elevation(&Sky::afternoon()) - 41.3).abs() < 1.0, "{}", sun_elevation(&Sky::afternoon()));
        assert_eq!(sun_elevation(&Sky::NIGHT), -18.0);
        assert_eq!(sun_elevation(&Sky::moon()), -18.0);
        // Twilight with no sun given: its depth from its strength.
        let tw = |w: i64, uw: i64| sun_elevation(&Sky { sky_w_m2: w, moon_uw_m2: uw, ..Sky::NIGHT });
        for e in [0.0, -2.0, -6.0, -12.0] {
            let s = fv_core::twilight::sky(fv_core::twilight::clear_lux(e), Sky::NIGHT.sun_dir, true);
            assert!((sun_elevation(&s) as f64 - e).abs() < 0.05, "{e}°: {}", sun_elevation(&s));
        }
        assert!(tw(7, 0) > tw(3, 0) && tw(3, 0) > tw(1, 0) && tw(1, 0) > tw(0, 300_000));
        // An overcast day keeps its day.
        assert_eq!(sun_elevation(&Sky { sky_w_m2: 150, clear: false, ..Sky::NIGHT }), 90.0);
        // A sun given below the horizon is used as given.
        assert!((sun_elevation(&Sky { sky_w_m2: 2, sun_dir: [0, 65_536, 1_144], ..Sky::NIGHT }) + 1.0).abs() < 0.05);
    }

    #[test]
    fn colours_have_luminance_one() {
        for sky in [Sky::afternoon(), Sky::moon(), Sky { sun_w_m2: 200, sun_dir: [60_000, 0, -6_000], sky_w_m2: 20, ..Sky::NIGHT }] {
            let l = look(&sky, [0; 3], None, 1.0, 0.6, None);
            for c in [l.key, l.amb, l.night] { assert!((luma([c[0], c[1], c[2]]) - 1.0).abs() < 1e-4) }
        }
    }
}
