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
//! dusk, near-white light by day, the eye's blue by night. The sky's own
//! colours have their own keys (`SKY_KEYS`), and greying under cloud
//! follows how much of the daylight still comes straight from the sun
//! (`cloudiness`).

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
    /// By a fire: how much brighter the night's own light shows to an eye
    /// adapted to the night alone (lib.rs `current_night`; 1 without one).
    pub(crate) fn set_night_ratio(&mut self, r: f32) { self.adapt[2] = r }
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
    // (Its sky colours only end the warm sky's key, `sky_keys`.)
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
/// The share of the light on level ground under a moon that comes from the
/// sky it brightens (moonlight scattered by the air): a full-moon sky of
/// about 18 mag/arcsec² (0.007 cd/m², so π·L = 0.02 lx on the ground)
/// against the moon's ~0.2 lx (Krisciunas & Schaefer 1991, "A model of the
/// brightness of moonlight", PASP 103, 1033).
const MOON_SKY_SHARE: f32 = 0.1;
/// The eye's moonless night sky against the table's 2° sky (its zenith's
/// light, 0.050), as worked out on the open meadow (fv-render
/// tests/dusk_eye.rs: 0.022 by starlight): where the sky's brightness falls
/// to, in even log steps, from 2° to 18° below.
const STARLIT_OF_DUSK_SKY: f32 = 0.45;
const ADAPT_MIN_CURVE: f32 = 0.2;
/// Overcast: the sky's grey (zenith, horizon), and how much of the
/// keyframes' colour is left under cloud. (Measured overcast skies are
/// close to neutral, a little bluish, never warm: Lee and Hernández-Andrés,
/// "Colors of the daytime overcast sky", Applied Optics 44(27), 2005.)
const CLOUD_TOP: u32 = 0x3a4252;
const CLOUD_LOW: u32 = 0x6a7080;
const CLOUD_COLOUR: f32 = 0.3;
/// The cloud cover (0 … 1, as `cloudiness` reads it) at which the sky
/// starts to grey, and from which it is the overcast grey. A clear day's
/// light reads as up to about a quarter cloud (`Sky::afternoon`, 0.25).
const GREY_FROM: f32 = 0.27;
const GREY_FULL: f32 = 0.78;

/// The sky's own colours by the sun's height, clear (sRGB as it should
/// show): zenith, horizon, the glow round the sun and its strength, and
/// the haze's colour. Placed by what is seen in clear skies: the warm
/// "golden hour" sky with the sun below about +6° (photographers' rule,
/// down to −4°), the purple light of twilight strongest with the sun 3–4°
/// down and gone by −6° (WMO International Cloud Atlas, "Purple light";
/// Lee and Hernández-Andrés, "Measuring and modeling twilight's purple
/// light", Applied Optics 42(3), 2003), and a plain blue sky, no warmth
/// left at the horizon, once the sun is well clear of the haze, here from
/// 13°. The warm key is held to 8.5° (not 6°) so the dusk look the owner
/// chose for figures' backs at 8.5° (figure_look.rs) keeps its colour.
struct SkyKey { elev: f32, zenith: [f32; 3], horizon: [f32; 3], glow: [f32; 3], glow_k: f32, haze: [f32; 3] }

fn sky_key(elev: f32, zenith: u32, horizon: u32, glow: u32, glow_k: f32, haze: u32) -> SkyKey {
    SkyKey { elev, zenith: shown_as(zenith), horizon: shown_as(horizon), glow: shown_as(glow), glow_k, haze: shown_as(haze) }
}

fn sky_keys() -> [SkyKey; 7] {
    let key = |k: &Key| sky_key(k.elev, k.zenith, k.horizon, k.glow, k.glow_k, k.haze);
    // The low warm sky: 2° (sunset's orange-rose) to 8.5°, where it is
    // as it was three-quarters of the way to the old 10° key's peach.
    let (low, peach) = (key(&KEYS[2]), key(&KEYS[3]));
    let t = (8.5 - low.elev) / (peach.elev - low.elev);
    let warm = SkyKey { elev: 8.5, zenith: mix(low.zenith, peach.zenith, t), horizon: mix(low.horizon, peach.horizon, t), glow: mix(low.glow, peach.glow, t), glow_k: low.glow_k + (peach.glow_k - low.glow_k) * t, haze: mix(low.haze, peach.haze, t) };
    [key(&KEYS[0]), key(&KEYS[1]), low, warm, sky_key(13.0, 0x4a6e9e, 0xa0bccc, 0x000000, 0.0, 0x98acbc), key(&KEYS[4]), key(&KEYS[5])]
}

/// How cloudy a daylit sky is, 0 (clear) … 1 (overcast), read from how much
/// of its light still comes straight from the sun: the beam (on a face
/// square to it) over the skylight. Under the game's clear sky that is
/// 1000·sin(h)^0.6 over 60·√sin(h) (fv-showcase `weather::sky_at`, fv-wasm
/// tests/sky.rs), about 16 at any height; cloud c cuts the beam by 1 − 0.9c
/// and lifts the skylight by 1 + 7c/3, which is undone here. None when
/// there is no beam to read (twilight, night, or a sky given with no sun).
pub(crate) fn cloudiness(sky: &Sky, elev: f32) -> Option<f32> {
    if sky.sun_w_m2 <= 0 || sky.sky_w_m2 <= 0 || elev <= 0.0 { return None }
    let up = elev.to_radians().sin().max(1e-3);
    let q = (sky.sun_w_m2 as f32 / sky.sky_w_m2 as f32) / (1000.0 / 60.0 * up.powf(0.1));
    Some(((1.0 - q) / (0.9 + 7.0 / 3.0 * q)).clamp(0.0, 1.0))
}
/// How cloudy a twilight sky is (no beam to read), 0 … 1. With the sun
/// down, from how much of a clear twilight's light it gives at the sun's
/// height (fv-showcase weather.rs cuts it by 1 − 0.7 × cover), fading out
/// from 6° to 12° below the horizon, where the twilight is too faint beside
/// the moon and stars to tell (None there, as at night, and with a beam).
/// With the sun still up, its light a blend of the cloudy day's and the
/// horizon's, the brightness can't tell the cloud: `held`, the last read
/// from the beam (before the beam ended at 1.15°), if any.
pub(crate) fn twilight_cover(sky: &Sky, elev: f32, held: Option<f32>) -> Option<f32> {
    if sky.sun_w_m2 > 0 || elev >= 2.0 || elev <= -12.0 { return None }
    if elev > 0.0 { return held }
    let clear = fv_core::twilight::lux_of(&fv_core::twilight::clear_sky(elev as f64, sky.sun_dir)) as f32;
    let have = sky.sky_w_m2.max(0) as f32 * fv_core::twilight::SKY_LM_PER_W as f32 + twilight_rest(sky) * fv_core::twilight::OVERHEAD_LM_PER_W as f32;
    let shade = (have / clear.max(1e-9)).clamp(0.0, 1.0);
    Some(((1.0 - shade) / 0.7).clamp(0.0, 1.0) * smoothstep(-12.0, -6.0, elev))
}
fn smoothstep(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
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

/// `a` to `b` by `t` in log light (each a ten-thousandth at least, so a
/// black key fades out over its span rather than dropping at the end).
fn mix_log(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|k| { let (x, y) = (a[k].max(1e-4), b[k].max(1e-4)); x * (y / x).powf(t) })
}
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

/// The sky's light on level ground (W/m²) in full: the whole watts and,
/// for a twilight sky (fv-core twilight.rs), the rest it sends through the
/// moon's channel from straight overhead; a real moon is left out.
fn sky_w_m2(sky: &Sky) -> f32 {
    let rest = twilight_rest(sky) as f64 * fv_core::twilight::OVERHEAD_LM_PER_W / fv_core::twilight::SKY_LM_PER_W;
    sky.sky_w_m2.max(0) as f32 + rest as f32
}

/// The twilight left under a whole W/m² in the moon's channel (W/m²):
/// all of it while the channel comes from overhead; once a moon is up the
/// two share it (fv-showcase weather.rs sums them), so as much of it as a
/// clear twilight would leave at the sun's height (`fv_core::twilight`),
/// and the moon the rest: no jump as the moon rises.
fn twilight_rest(sky: &Sky) -> f32 {
    let all = sky.moon_uw_m2.max(0) as f32 * 1e-6;
    if sky.moon_dir == Sky::NIGHT.moon_dir { return all }
    let clear = fv_core::twilight::clear_sky(sun_elevation(sky) as f64, sky.sun_dir);
    all.min(clear.moon_uw_m2.max(0) as f32 * 1e-6)
}

/// How much it is night for `sky`: no sun or skylight, 1; 20 W/m² or
/// more, 0.
pub(crate) fn nightness(sky: &Sky) -> f32 {
    // (The sky's light in full: twilight below a whole W/m² keeps the rest
    // in the overhead channel, fv-core twilight.rs.)
    let daylight = sky.sun_w_m2.max(0) as f32 + sky_w_m2(sky);
    ((20f32.log10() - (daylight + 0.01).log10()) / 2.0).clamp(0.0, 1.0)
}

/// The look for `sky`, drawn from a camera centred on `centre` (cells),
/// with the lowest ground seen at `floor_z` (cells; None: the centre's
/// height), at `exposure` (W/m², summed bands, as chosen for the frame),
/// through the tone curve `curve`. With night adaptation, `middle` is the
/// light (W/m²) on the scene's middle surface: below the exposure the curve
/// flattens until that shows at least as [`ADAPT_KEY`].
/// The sky, its glow and the air's haze are drawn `dim` × as bright (the
/// eye's own: how much dimmer than by day it shows its key), so by night
/// they darken with the land, the sky staying lighter than the ground.
pub(crate) fn look(sky: &Sky, centre: [i32; 3], floor_z: Option<i32>, exposure: f32, curve: f32, middle: Option<(f32, f32)>, dim: f32) -> Look {
    look_held(sky, centre, floor_z, exposure, curve, middle, None, dim, None)
}

/// [`look`], with the cloud last read from the sun's beam (`held`), for a
/// twilight with the sun still up (see [`twilight_cover`]).
#[allow(clippy::too_many_arguments)]
pub(crate) fn look_held(sky: &Sky, centre: [i32; 3], floor_z: Option<i32>, exposure: f32, curve: f32, middle: Option<(f32, f32)>, plain: Option<f32>, dim: f32, held: Option<f32>) -> Look {
    let elev = sun_elevation(sky);
    let i = KEYS.iter().rposition(|k| k.elev <= elev).unwrap_or(0).min(KEYS.len() - 2);
    let (a, b) = (&KEYS[i], &KEYS[i + 1]);
    let t = ((elev - a.elev) / (b.elev - a.elev)).clamp(0.0, 1.0);
    let m = |x: u32, y: u32, f: fn(u32) -> [f32; 3]| mix(f(x), f(y), t);
    let s = |x: f32, y: f32| x + (y - x) * t;
    let (mut key, mut amb) = (unit(m(a.sun, b.sun, lin)), unit(m(a.shade, b.shade, lin)));
    let sk = sky_keys();
    let j = sk.iter().rposition(|k| k.elev <= elev).unwrap_or(0).min(sk.len() - 2);
    let (p, q) = (&sk[j], &sk[j + 1]);
    let u = ((elev - p.elev) / (q.elev - p.elev)).clamp(0.0, 1.0);
    // Below the sun's 2° key (twilight) the glow is blended in log light:
    // each degree loses the same fraction, as twilight's light does
    // (fv-core twilight.rs), not most of it in the last degree before a
    // key (it fell 85 % between -5° and -6°, then stopped dead). The sky's
    // own colours are blended as before, their brightness set below 2° by
    // the sky's rule further down (a log blend of each channel turned the
    // hue back toward orange). Above, as before (the approved dusk at 8.5°
    // is unchanged).
    let blend = if q.elev <= 2.0 { mix_log } else { mix };
    let (mut top, mut low) = (mix(p.zenith, q.zenith, u), mix(p.horizon, q.horizon, u));
    let glow = blend(p.glow, q.glow, u);
    let mut glow_k = p.glow_k + (q.glow_k - p.glow_k) * u;
    let mut haze = mix(p.haze, q.haze, u);
    let mut haze_m = s(a.haze_m, b.haze_m);
    // Under cloud: no sun's colour of its own, a grey sky, thicker air;
    // greying smoothly with the cover, the overcast grey from about three
    // quarters (an overcast flag is overcast).
    let w = if sky.clear { cloudiness(sky, elev).or_else(|| twilight_cover(sky, elev, held)).map_or(0.0, |c| smoothstep(GREY_FROM, GREY_FULL, c)) } else { 1.0 };
    // The zenith the table and the cloud give at the sun's 2° key, for the
    // sky's rule below 2° (it falls from there).
    let mut top_at_2 = sky_keys().iter().find(|k| k.elev == 2.0).expect("the 2° key").zenith;
    if w > 0.0 {
        let grey = |c: [f32; 3]| mix([1.0; 3], c, CLOUD_COLOUR);
        let dull = unit(grey(amb));
        amb = unit(mix(amb, dull, w));
        key = unit(mix(key, dull, w));
        let dim = (sky.sky_w_m2 as f32 / 120.0).clamp(0.15, 1.0);
        let (ctop, clow) = (shown_as(CLOUD_TOP).map(|c| c * dim), shown_as(CLOUD_LOW).map(|c| c * dim));
        top = mix(top, ctop, w);
        low = mix(low, clow, w);
        top_at_2 = mix(top_at_2, ctop, w);
        haze = mix(haze, mix(clow, ctop, 0.3), w);
        glow_k *= 1.0 - w;
        haze_m *= 1.0 - 0.6 * w;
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
    let full_lift = if middle.is_some() { 2.0 * ((exposure.max(1e-9).log10() - LIFT_FROM_LOG10) / 0.5).clamp(0.0, 1.0) } else { 0.0 };
    // Never so much lift that the scene's middle shows brighter than to the
    // eye with no fire in view, even by the steepest curve (see
    // `adapted_curve`): gain ≤ (plain ÷ ratio)^curve.
    let full_lift = match (middle, plain) {
        (Some((l, _)), Some(p)) if l > 0.0 && p > 0.0 && nightness > 0.0 && l < exposure => {
            let most = ((l / p).min(1.0) / (l / exposure)).powf(curve);
            full_lift.min(((most - 1.0) / nightness).max(0.0))
        }
        _ => full_lift,
    };
    let lift = full_lift * middle.map_or(0.0, |(_, w)| w);
    let (mut top, mut low, glow, haze) = (top.map(|c| c * dim), low.map(|c| c * dim), glow.map(|c| c * dim), haze.map(|c| c * dim));
    // The sky's brightness (its colours, hue and richness, the table's at
    // every height): the table's own down to the sun's 2° key, the eye's
    // sky by night, and between them falling in even log steps, never
    // rising and never dipping to black (WO28, the lead's rule).
    //
    // The eye's sky: a sky of luminance L lights level ground with πL, so
    // it shows as a surface of albedo 1 lit by that, through the same
    // exposure and curve as the land: by starlight (all sky) several times
    // as bright as grass (albedo ~0.15), by moonlight about as bright (the
    // moon's light scattered, `MOON_SKY_SHARE`), round a fire, whose light
    // sets the exposure, dark. The log steps run from the table's 2° sky to
    // the eye's moonless night sky at -18° (`STARLIT_OF_DUSK_SKY` of it);
    // the darker of that and the eye's sky shows, and the eye's sky alone
    // from -18° (the sun is held there all night), over the degree before.
    if elev < 2.0 {
        let luma = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        // (The moon's channel holds the twilight left under a whole W/m²
        // too, with the moon once it's up: the moon is what's beyond the
        // twilight there, `twilight_rest`. And the stars are always there.)
        let moon = if sky.moon_dir == Sky::NIGHT.moon_dir { 0.0 } else { (sky.moon_uw_m2.max(0) as f32 * 1e-6 - twilight_rest(sky)).max(0.0) };
        // (Dimmed by the eye as the table's colours are, `dim`, besides the
        // exposure: the land is dimmed by night in the shader as well, and
        // so the starlit sky shows near the physical ratio to grass, 27
        // against 13 in sRGB, about 5:1 in light against 6.7.)
        let eye = ((sky_w_m2(sky) + MOON_SKY_SHARE * moon) / exposure.max(1e-12)).powf(curve) * dim;
        // (Not dimmed by the eye: the eye's sky, which it meets at -18°,
        // is. So a scene whose key is under about 0.05 W/m² as the sun
        // crosses 2°, deep shade at sunset, sees its sky lift there by
        // `dim`: the approved strip is drawn with the eye undimmed at 2°.)
        let at_2 = luma(top_at_2).max(1e-6);
        let t = ((2.0 - elev) / 20.0).clamp(0.0, 1.0);
        let steps = at_2 * STARLIT_OF_DUSK_SKY.powf(t);
        let darker = steps.min(eye);
        let want = darker + (eye - darker) * smoothstep(-17.0, -18.0, elev);
        // A sky that sends no light at all (`Sky::NIGHT` as it is, without
        // the stars' own that the game's twilight adds): the steps' night
        // sky, not black.
        // (Seen by the eye as the stars' light would be, so round a fire it
        // is dark, and never brighter than the steps' night sky.)
        let starlit = (fv_core::twilight::NIGHT_SKY_LUX / fv_core::twilight::SKY_LM_PER_W) as f32;
        let floor = (at_2 * STARLIT_OF_DUSK_SKY).min((starlit / exposure.max(1e-12)).powf(curve) * dim);
        let want = if eye > 0.0 { want } else { want.max(floor) };
        // The horizon: the table's against its zenith, by night (seen
        // through several times the air, Krisciunas & Schaefer's airmass
        // term) about twice the zenith.
        let ratio = luma(low) / luma(top).max(1e-6);
        let ratio = ratio + (2.0 - ratio) * smoothstep(-6.0, -12.0, elev);
        let to = |c: [f32; 3], l: f32| { let have = luma(c); if have > 1e-6 { c.map(|v| v * l / have) } else { [l; 3] } };
        top = to(top, want.min(1.0));
        low = to(low, (ratio * want).min(1.0));
    }
    let key_depth = (centre[0] + centre[1] + centre[2]) as f32;
    // Depth key steps of 1 are 1/√3 cell along the line of sight.
    let per_key = CELL_M / 3f32.sqrt() / haze_m;
    Look {
        // The sim's own warmth beyond the sun's or sky's (firelight) kept whole.
        key: v4(key, 1.0),
        // The visible part (red, green, blue: 55 %) of the sky's light.
        // (In full: twilight under a whole W/m² keeps the rest in the
        // overhead channel, fv-core twilight.rs; read as whole watts, it
        // was 0 from about 3° down, and every face counted as sunlit.)
        amb: v4(amb, 0.55 * sky_w_m2(sky)),
        sky_top: v4(top, sun_x),
        sky_low: v4(low, glow_k),
        glow: v4(glow, if sky.clear { s(a.mist, b.mist) * (1.0 - w) } else { 0.0 }),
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
        adapt: [middle.map_or(curve, |(l, w)| curve + (adapted_curve(curve, l / exposure, plain.map(|p| l / p), nightness, full_lift) - curve) * w), middle.map_or(0.0, |(_, w)| w), 0.0, 0.0],
    }
}

/// The tone curve below the exposure for a scene whose middle surface gets
/// `ratio` × the exposure's light, `nightness` and `lift` as in `look`:
/// `curve`, or flatter where that would show the middle, through night's
/// dimming and lift (light.wgsl `shown`, for light deep in night vision),
/// darker than [`ADAPT_KEY`]; by day always `curve`. Never so flat that the
/// middle shows brighter than to the eye with no fire in view, at
/// `plain` (the middle's light over the exposure without the fire, by
/// `curve`, unlifted): a fire never brightens the land it doesn't light.
fn adapted_curve(curve: f32, ratio: f32, plain: Option<f32>, nightness: f32, lift: f32) -> f32 {
    if !(ratio > 0.0 && ratio < 1.0) || nightness <= 0.0 { return curve }
    let night_gain = 1.0 + lift * nightness;
    let key = (ADAPT_KEY / night_gain).min(0.99);
    // (ratio^c · gain ≤ plain^curve.)
    let floor = plain.filter(|p| *p > 0.0).map_or(ADAPT_MIN_CURVE, |p| (curve * p.min(1.0).ln() - night_gain.ln()) / ratio.ln());
    let want = (key.ln() / ratio.ln()).max(floor).clamp(ADAPT_MIN_CURVE, curve);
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
            let s = fv_core::twilight::sky(fv_core::twilight::clear_lux(e) + fv_core::twilight::NIGHT_SKY_LUX, Sky::NIGHT.sun_dir, true);
            assert!((sun_elevation(&s) as f64 - e).abs() < 0.05, "{e}°: {}", sun_elevation(&s));
        }
        assert!(tw(7, 0) > tw(3, 0) && tw(3, 0) > tw(1, 0) && tw(1, 0) > tw(0, 300_000));
        // An overcast day keeps its day.
        assert_eq!(sun_elevation(&Sky { sky_w_m2: 150, clear: false, ..Sky::NIGHT }), 90.0);
        // A sun given below the horizon is used as given.
        assert!((sun_elevation(&Sky { sky_w_m2: 2, sun_dir: [0, 65_536, 1_144], ..Sky::NIGHT }) + 1.0).abs() < 0.05);
    }

    /// Hue (degrees) and saturation (HSV) of a colour.
    fn hue_sat(c: [f32; 3]) -> (f32, f32) {
        let (mx, mn) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        let d = (mx - mn).max(1e-9);
        let h = if mx == c[0] { 60.0 * ((c[1] - c[2]) / d).rem_euclid(6.0) } else if mx == c[1] { 60.0 * ((c[2] - c[0]) / d + 2.0) } else { 60.0 * ((c[0] - c[1]) / d + 4.0) };
        (h, if mx > 0.0 { (mx - mn) / mx } else { 0.0 })
    }

    /// A day sky with the sun `elev` degrees up under cloud cover `c`, as
    /// fv-showcase's `weather::sky_at` makes it.
    fn day(elev: f64, c: f64) -> Sky {
        let (u, h) = (elev.to_radians().sin(), elev.to_radians().cos());
        let sun = 1000.0 * u.powf(0.6) * (1.0 - 0.9 * c);
        let sky = (60.0 + 140.0 * c) * u.sqrt();
        Sky { sun_w_m2: sun as i64, sun_dir: [0.6 * h, 0.8 * h, -u].map(|v| (v * 65_536.0) as i64), sky_w_m2: sky as i64, clear: c < 0.85, ..Sky::NIGHT }
    }

    #[test]
    fn cloud_is_read_back_from_the_light() {
        for (e, c) in [(15.0, 0.0), (15.0, 0.4), (15.0, 0.75), (15.0, 0.835), (40.0, 0.5), (5.0, 0.3)] {
            let got = cloudiness(&day(e, c), sun_elevation(&day(e, c))).unwrap();
            assert!((got - c as f32).abs() < 0.06, "sun {e}°, cloud {c}: read {got:.3}");
        }
        assert!(cloudiness(&Sky::afternoon(), 41.0).unwrap() < GREY_FROM);
        assert_eq!(cloudiness(&Sky { sky_w_m2: 2, ..Sky::NIGHT }, -1.0), None);
    }

    /// December's noon, the sun 15° up: blue when clear, grey (the
    /// overcast's own blue-grey, nothing pink) at 75 % cloud or more.
    #[test]
    fn a_winter_noon_is_blue_when_clear_and_grey_under_cloud() {
        let lk = |c: f64| look(&day(15.0, c), [0; 3], None, 1.0, 0.6, None, 1.0);
        let clear = lk(0.0);
        for (name, col) in [("zenith", clear.sky_top()), ("horizon", clear.low_sky())] {
            let (h, s) = hue_sat(col);
            assert!((190.0..=230.0).contains(&h) && s > 0.25, "clear {name}: hue {h:.0}°, saturation {s:.2}");
        }
        assert_eq!(clear.sky_low[3], 0.0, "no sunset glow at 15°");
        let overcast = hue_sat(shown_as(CLOUD_LOW)).1;
        let mut last = hue_sat(clear.low_sky()).1;
        for c in [0.2, 0.4, 0.6, 0.75, 0.835, 0.92] {
            let l = lk(c);
            let (h, s) = hue_sat(l.low_sky());
            assert!(s <= last + 1e-4, "saturation falls with cloud: {s:.3} at {c}, {last:.3} before");
            last = s;
            if c >= 0.75 {
                assert!((s - overcast).abs() < 0.03 && (190.0..=240.0).contains(&h), "{c} cloud: horizon hue {h:.0}°, saturation {s:.3} (overcast {overcast:.3})");
                let (zh, zs) = hue_sat(l.sky_top());
                assert!((190.0..=240.0).contains(&zh) && zs < 0.45, "{c} cloud: zenith hue {zh:.0}°, saturation {zs:.3}");
                assert!(l.sky_low[3] < 0.01, "no glow under cloud");
            }
        }
        assert!(hue_sat(lk(0.4).low_sky()).1 > overcast + 0.05, "40 % cloud is not yet overcast");
    }

    /// Under part cloud the sky darkens smoothly through the sun's 2° key
    /// and its handing over to twilight at 1.15° (the beam's end), as the
    /// films' sky (fv-showcase weather.rs) gives it: no step brighter.
    #[test]
    fn a_part_cloudy_dusk_has_no_step_at_the_twilight() {
        let tw = fv_core::twilight::TOP_UP;
        let day = |up: f64, cloud: f64| -> (i64, i64) { ((1000.0 * up.powf(0.6) * (1.0 - 0.9 * cloud)).max(0.0) as i64, ((60.0 + 140.0 * cloud) * up.sqrt()) as i64) };
        for cloud in [0.3, 0.6, 0.8] {
            let sky = |e: f64| {
                let (h, up) = (e.to_radians().cos(), e.to_radians().sin());
                let dir = [0.6 * h, 0.8 * h, -up].map(|v| (v * 65_536.0) as i64);
                if up > tw { let (b, d) = day(up, cloud); return Sky { sun_w_m2: b, sun_dir: dir, sky_w_m2: d, clear: cloud < 0.85, ..Sky::NIGHT } }
                let (b, d) = day(tw, cloud);
                let top = (b * (tw * 65_536.0) as i64 / 65_536) as f64 * fv_core::twilight::SUN_LM_PER_W + d as f64 * fv_core::twilight::SKY_LM_PER_W;
                fv_core::twilight::sky(fv_core::twilight::lux(e, 1.0 - 0.7 * cloud, top), dir, cloud < 0.85)
            };
            let (mut last, mut held) = (f32::MAX, None);
            for k in 0..=110 {
                let e = 2.5 - 0.05 * k as f64;
                let s = sky(e);
                // (Held as the renderer holds it.)
                if let Some(c) = cloudiness(&s, e as f32) { held = Some(c) }
                let top = luma(look_held(&s, [0; 3], None, 1.0, 0.6, None, None, 1.0, held).sky_top());
                // (A twentieth: the beam and the twilight tell the cloud a little
                // differently; well under a display step, a third of a stop.)
                assert!(top <= last * 1.05, "cloud {cloud}, sun {e:.2}°: the sky brightens from {last:.4} to {top:.4}");
                if last < f32::MAX { assert!(top >= last * 0.85, "cloud {cloud}, sun {e:.2}°: the sky drops from {last:.4} to {top:.4}") }
                last = top;
            }
        }
    }

    /// The clear dusk, sun 8° down to −2°, as before: the low sky rose,
    /// reddening as the sun sinks, under a deepening purple-blue zenith;
    /// past −2° the rose goes to the twilight's purple (−4°). (Hues are of
    /// the colours before the tone curve, where orange reads near 10°.)
    #[test]
    fn the_clear_dusk_goes_rose_then_purple_blue() {
        let sky = |e: f64| { let (u, h) = (e.to_radians().sin(), e.to_radians().cos()); Sky { sun_w_m2: if e > 0.0 { 200 } else { 0 }, sun_dir: [0.6 * h, 0.8 * h, -u].map(|v| (v * 65_536.0) as i64), sky_w_m2: 15, ..Sky::NIGHT } };
        let at = |e: f64| look(&sky(e), [0; 3], None, 1.0, 0.6, None, 1.0);
        let mut last = (f32::MAX, f32::MAX);
        for e in [8.0, 6.0, 4.0, 2.0, 1.0, 0.0, -1.0, -2.0] {
            let l = at(e);
            let ((h, s), (zh, zs), top) = (hue_sat(l.low_sky()), hue_sat(l.sky_top()), luma(l.sky_top()));
            assert!(h < 15.0 && h < last.0 && s > 0.65, "{e}°: low sky hue {h:.1}°, saturation {s:.2}");
            assert!((220.0..=240.0).contains(&zh) && zs > 0.6 && top <= last.1, "{e}°: zenith hue {zh:.0}°, saturation {zs:.2}");
            last = (h, top);
        }
        let (h, _) = hue_sat(at(-4.0).low_sky());
        assert!((300.0..360.0).contains(&h), "−4°: low sky hue {h:.0}°");
    }

    #[test]
    fn colours_have_luminance_one() {
        for sky in [Sky::afternoon(), Sky::moon(), Sky { sun_w_m2: 200, sun_dir: [60_000, 0, -6_000], sky_w_m2: 20, ..Sky::NIGHT }] {
            let l = look(&sky, [0; 3], None, 1.0, 0.6, None, 1.0);
            for c in [l.key, l.amb, l.night] { assert!((luma([c[0], c[1], c[2]]) - 1.0).abs() < 1e-4) }
        }
    }
}
