//! Light on the far, kept land (WO28, view only).
//!
//! The valley's cells and blocks that the simulation doesn't light at 10 cm
//! (fv-wasm's `Valley`) are drawn with shares, not light: how much of the
//! sun reaches a face toward it, how much of the sky above it sees, and how
//! much of the moon reaches it, each traced once (again when the sun or
//! moon has moved a degree). Light is the shares times the sky now, worked
//! out where it's drawn (fv-render's shader, from [`FarLight::gpu`]), so
//! all the far land follows the sky in the frame the sky changes, with
//! nothing sent again. The same sum on the CPU is [`FarLight::lit`]
//! (fv-wasm's refined cells not lit yet, the exposure's sample, the
//! checks); the shader's copy is in fv-render's `shader.wgsl` (`far_lit`).
//!
//! Its constants were fitted to the simulation's light on the same cells
//! (fv-wasm's `valley` module notes; examples `valley_light`, `seam_sky`).
//! The sky comes in as fv-core's `rad::Sky` holds it ([`SkyIn`]), copied, so
//! this crate needs no fv-core; fv-wasm's tests check [`BANDS_5778`] and
//! [`MOON_REFLECTANCE`] against fv-core's.

/// A far cell's or block's open faces in the world (not turned with the
/// view: light doesn't turn), and whether it's porous (a tuft of grass or
/// leaves): [`Shares::faces`].
pub const PX: u8 = 1;
pub const NX: u8 = 2;
pub const PY: u8 = 4;
pub const NY: u8 = 8;
pub const PZ: u8 = 16;
pub const POROUS: u8 = 32;

/// One far cell's or block's light as shares (each a byte, [`share_q`]),
/// its open faces ([`PX`] …), and `key`, where it is in the world (fixed
/// while it's there, whatever the view's turn: the exposure's sample is
/// chosen by it).
///
/// The sun's share is its last three traces: `sun` the latest, `was` the
/// one before, `older` the one before that, and `odd` whether the latest
/// was traced in an odd-numbered sweep. The whole field is drawn moving
/// from one sweep's shadows to the next together, by [`FarLight::blend`]
/// (a sweep traces nearest the focus first, and drawing each trace as it
/// came sent a front of new shadow across the land).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Shares { pub sun: u8, pub was: u8, pub older: u8, pub odd: bool, pub sky: u8, pub moon: u8, pub faces: u8, pub key: u32 }

impl Shares {
    /// Shares with no history: each of the sun's traces the same.
    pub fn new(sun: u8, sky: u8, moon: u8, faces: u8, key: u32) -> Shares { Shares { sun, was: sun, older: sun, odd: false, sky, moon, faces, key } }

    /// The sun's share as drawn with `blend` ([`FarLight::blend`]).
    pub fn sun_drawn(&self, blend: [f32; 2]) -> f32 {
        let (from, to) = match blend[1] as i32 {
            1 | 2 if self.odd == (blend[1] as i32 == 2) => (self.older, self.was),
            1 | 2 => (self.was, self.sun),
            _ => return share_of(self.sun),
        };
        let w = blend[0].clamp(0.0, 1.0);
        // (As the shader's `mix`: exactly either trace at either end.)
        share_of(from) * (1.0 - w) + share_of(to) * w
    }
}

/// A share (0–1) in a byte, as its square root: fine near nothing (a deep
/// shade's 1/65 000), to under 1 % near all.
pub fn share_q(t: f32) -> u8 { (t.clamp(0.0, 1.0).sqrt() * 255.0).round() as u8 }
/// [`share_q`]'s inverse (the shader's is the same sum).
pub fn share_of(q: u8) -> f32 { let r = q as f32 / 255.0; r * r }

/// Share of the sky's light an open solid top catches (the rest of the
/// sky's light fv-core sends lands elsewhere: sides, the air, below the
/// grass); a solid's open side, half the sky's share (fv-wasm `shares_at`).
/// Fitted apart from the sun's, where the sky's light is alone: refined
/// soil under 150 W/m² of overcast sky (fv-wasm example `light_fit --
/// cloud`; the sky share traced from five rays, fv-wasm `SKY_UP`) gets
/// this on the mean (×1.01). The sun's term needed no change: in the
/// afternoon sunlit soil comes out ×0.94–1.14 kind by kind. (0.15, fitted
/// with the sun, hid a sky share of one ray straight up that left soil
/// under leaves at a fifteenth of its light.)
pub const SKY_OPEN: f32 = 0.25;
/// The same for a tuft's top (grass, leaves), fitted under an overcast
/// noon, the sky's light alone (fv-wasm example `seam_sky -- cloud`:
/// refined grass under 150 W/m² of skylight gets 95.2 W/m²; fitted by
/// `far_light_fit`; 0.6558 and 65.0 W/m² before the sky's light came in at
/// a detailed window's sides too). The sky's light
/// reaches a tuft from all round; the soil under tufts, through them.
pub const SKY_OPEN_TUFT: f32 = 0.9561;
/// Light bounced round about, as a share of the sun's (each band); the
/// moon's the same. Fitted to the cells round a tree in the afternoon that
/// neither sun nor sky reaches (fv-wasm example `far_light_fit`); 0.012
/// before leaves and blades had their real surface, which soaks it up.
pub const BOUNCE: f32 = 0.0022;
/// The light arriving at a tuft (grass, leaves), as fv-core's view gives
/// it (`fv_core::view::arriving`), against the light on an open top: fit
/// to the simulation (fv-wasm `light_check`, `seam_check`: with 1 the far
/// tufts read 0.75 to 0.86 of the simulation's, kind by kind). Above 1: a
/// tuft lets light in through its sides too, and the view takes its path
/// through a cell as 1.5 edges (`fv_core::view::CATCH_PATH`).
pub const TUFT: f32 = 1.25;
/// Moonlight's share that open tops catch as the simulation lights them
/// (fitted, fv-wasm example `seam_sky`: refined grass under the twilight's
/// 0.65 W/m² from overhead gets 0.195 W/m², this light without it 0.204,
/// [`TUFT_SUN`] taken).
pub const MOON_FIT: f64 = 0.957;
/// How a tuft (grass, leaves) catches the sun by its height: this times the
/// square root of its sine (a low sun lights the blades' sides as well as
/// their tips), fitted to refined grass in the simulation (fv-wasm
/// `seam_sky`, the sun 4° to 60° up and under cloud: within 7 %).
pub const TUFT_SUN: f32 = 0.70;
/// And the sun's, by the sine `s` of its height: `A s^P (1 - B s)`, a smooth
/// curve fitted to refined grass (fv-wasm `seam_sky`, the sun alone, the
/// sky's share taken off, 2° to 60°). The simulation's own light on the
/// same grass jitters by up to ±7 % between sun heights 2° apart (its
/// sunbeams come down the columns in steps), which no smooth curve
/// follows: this one is 2.6 % off on average (`far_light_fit`; test
/// `far_grass_is_as_bright_as_refined_grass_on_average`).
pub const TUFT_SUN_FIT: [f32; 3] = [1.02, 0.77, 0.22];

/// What a tuft's top catches of a light from `d` (unit, toward it): the
/// sun's by [`TUFT_SUN_FIT`], the moon's (and the twilight's, from
/// overhead) by [`TUFT_SUN`] times the square root of its height.
pub fn tuft_catch(d: [f32; 3], sun: bool) -> f32 {
    if d[2] <= 0.0 { return 0.0 }
    let [a, p, b] = TUFT_SUN_FIT;
    if sun { a * d[2].powf(p) * (1.0 - b * d[2]) } else { TUFT_SUN * d[2].sqrt() }
}
/// The light's colour as it arrives (fitted: what bounces off the grass
/// and leaves greens it a little), red, green, blue.
pub const TINT: [f64; 3] = [1.0, 1.1, 0.91];
/// The skylight's split over red, green and blue, as fv-core sends it.
pub const SKY_BANDS: [f32; 3] = [0.15, 0.17, 0.23];
/// How sunlight at 5 778 K splits over fv-core's four bands (the rest,
/// red, green, blue): `fv_core::tables::tables().bands[5_778]` over 2³².
pub const BANDS_5778: [f64; 4] = [0.5110951294191182, 0.11297560017555952, 0.1278652548789978, 0.2480640155263245];
/// The moon's reflectance by band (`fv_core::rad::MOON_REFLECTANCE`).
pub const MOON_REFLECTANCE: [f64; 4] = [160.0, 120.0, 100.0, 80.0];

/// The sky's light, as fv-core's `rad::Sky` holds it.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct SkyIn {
    /// Direct sunlight on a face square to it, W/m², and the way it travels (Q16 unit).
    pub sun_w_m2: i64,
    pub sun_dir: [i64; 3],
    /// Skylight on an open flat face, W/m².
    pub sky_w_m2: i64,
    /// Direct moonlight (and the twilight, from overhead), µW/m², and the way it travels.
    pub moon_uw_m2: i64,
    pub moon_dir: [i64; 3],
}

/// The sky's light for far land, per visible band (red, green, blue).
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct FarLight {
    /// Sunlight on a face square to it, W/m²; the way toward the sun (unit).
    pub sun: [f32; 3],
    pub to_sun: [f32; 3],
    /// Skylight on an open flat face, W/m².
    pub sky: [f32; 3],
    /// Moonlight on a face square to it, W/m²; the way toward the moon.
    pub moon: [f32; 3],
    pub to_moon: [f32; 3],
    /// How the sun's shares are drawn ([`Shares::sun_drawn`]): `[w, k]`,
    /// k 0 the latest trace (the default); 1 or 2 a sweep even or odd
    /// under way (or due next), each share moved `w` (0 … 1, the same for
    /// all) from the trace before the one it would show to that one: for
    /// a share traced in that sweep, from the trace two before to the one
    /// before; for one not yet, from the one before to its latest.
    pub blend: [f32; 2],
}

/// The lowest sun or moon shadows are traced toward (0.3° up: the sine).
pub const LOW: f32 = 0.005;

impl FarLight {
    /// The light of `sky`: the sun's visible bands as fv-core splits
    /// sunlight, the sky's as it splits skylight, the moon's as sunlight
    /// times the moon's reflectance.
    pub fn of(sky: &SkyIn) -> FarLight {
        let b = BANDS_5778;
        let sun = [1, 2, 3].map(|k| (sky.sun_w_m2 as f64 * b[k] * TINT[k - 1]) as f32);
        let s = sky.sky_w_m2 as f32;
        let sum: f64 = (0..4).map(|k| b[k] * MOON_REFLECTANCE[k]).sum();
        let moon = [1, 2, 3].map(|k| (MOON_FIT * sky.moon_uw_m2 as f64 * 1e-6 * b[k] * MOON_REFLECTANCE[k] / sum.max(1e-9) * TINT[k - 1]) as f32);
        let to = |d: [i64; 3]| d.map(|v| -(v as f32) / 65536.0);
        FarLight { sun, to_sun: to(sky.sun_dir), sky: SKY_BANDS.map(|k| k * s), moon, to_moon: to(sky.moon_dir), blend: [0.0; 2] }
    }

    /// The light on a far cell or block with open `faces` ([`PX`] …) that
    /// `sun` of the sunlight reaches (on its faces toward the sun), `sky` of
    /// the sky above and `moon` of the moonlight: how square its faces are
    /// to the sun and moon now, times this sky. A solid catches the sun on
    /// each open face toward it; a tuft by its cross-section seen from
    /// above, as fv-core's sunbeams come down the columns.
    pub fn lit(&self, faces: u8, sun: f32, sky: f32, moon: f32) -> [f32; 3] {
        let (t, ko) = if faces & POROUS != 0 { (TUFT, SKY_OPEN_TUFT) } else { (1.0, SKY_OPEN) };
        let (cs, cm) = (face_cos_k(self.to_sun, faces, tuft_catch(self.to_sun, true)), face_cos(self.to_moon, faces));
        let mut l = [0.0f32; 3];
        for b in 0..3 {
            l[b] = t * (self.sun[b] * (cs * sun + BOUNCE) + self.sky[b] * ko * sky);
            l[b] += t * self.moon[b] * (cm * moon + BOUNCE);
        }
        l
    }

    /// [`FarLight::lit`] from shares as sent.
    pub fn lit_q(&self, s: &Shares) -> [f32; 3] { self.lit(s.faces, s.sun_drawn(self.blend), share_of(s.sky), share_of(s.moon)) }

    /// For the shader (fv-render's `Far`, six vec4s, std140): sun (w: [`BOUNCE`]),
    /// toward it (w: [`TUFT`]), sky times [`SKY_OPEN`] (w: what a tuft's top
    /// catches of the sun, [`tuft_catch`]), moon (w: of the moon), toward it (w:
    /// [`SKY_OPEN_TUFT`] over [`SKY_OPEN`], for a tuft's sky), and
    /// [`FarLight::blend`] (x, y).
    pub fn gpu(&self) -> [[f32; 4]; 6] {
        let v = |a: [f32; 3], w: f32| [a[0], a[1], a[2], w];
        [v(self.sun, BOUNCE), v(self.to_sun, TUFT), v(self.sky.map(|s| s * SKY_OPEN), tuft_catch(self.to_sun, true)), v(self.moon, tuft_catch(self.to_moon, false)), v(self.to_moon, SKY_OPEN_TUFT / SKY_OPEN), [self.blend[0], self.blend[1], 0.0, 0.0]]
    }

    /// Whether the moon (or the twilight in its channel) gives any light.
    pub fn has_moon(&self) -> bool { self.moon != [0.0; 3] }
}

/// How square the open `faces` are to `d` (unit, toward the light), summed:
/// a tuft only by its top. Nothing from below the horizon.
pub fn face_cos(d: [f32; 3], faces: u8) -> f32 { face_cos_k(d, faces, tuft_catch(d, false)) }

/// [`face_cos`] with what a tuft's top catches given (`k`).
pub fn face_cos_k(d: [f32; 3], faces: u8, k: f32) -> f32 {
    if d[2] <= 0.0 { return 0.0 }
    if faces & POROUS != 0 { return if faces & PZ != 0 { k } else { 0.0 } }
    let mut c = 0.0;
    for (p, n, a) in [(PX, NX, 0), (PY, NY, 1)] {
        if d[a] > 0.0 && faces & p != 0 { c += d[a] } else if d[a] < 0.0 && faces & n != 0 { c -= d[a] }
    }
    if faces & PZ != 0 { c += d[2] }
    c
}

/// The way shadows are traced toward a light the way `d` (unit): `d`, or
/// with it at or below the horizon, the point of the horizon under it (so
/// they're ready when it rises); straight up if it's overhead or nowhere.
pub fn toward(d: [f32; 3]) -> [f32; 3] {
    if d[2] >= LOW { return d }
    let h = (d[0] * d[0] + d[1] * d[1]).sqrt();
    if h < 1e-6 { return [0.0, 0.0, 1.0] }
    let k = (1.0 - LOW * LOW).sqrt() / h;
    [d[0] * k, d[1] * k, LOW]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sky_at(deg: f64, moon_uw: i64) -> SkyIn {
        let (u, h) = (deg.to_radians().sin(), deg.to_radians().cos());
        let q = |v: f64| (v * 65536.0) as i64;
        SkyIn {
            sun_w_m2: if u > 0.0 { (1000.0 * u.powf(0.6)) as i64 } else { 0 },
            sun_dir: [q(-0.6 * h), q(-0.8 * h), q(-u)],
            sky_w_m2: if u > 0.0 { (60.0 * u.sqrt()) as i64 } else { 0 },
            moon_uw_m2: moon_uw,
            moon_dir: [q(0.45), q(-0.35), q(-0.82)],
        }
    }

    /// Every combination of open faces, solid or tuft.
    fn all_faces() -> impl Iterator<Item = u8> { (1u8..64).filter(|f| f & 31 != 0) }

    #[test]
    fn shares_in_a_byte_light_within_two_percent_even_when_low() {
        // Noon, dusk (sun 4°) and the moon; every face set; shares down to
        // a fiftieth (night's exposure shows the low end).
        for (what, sky) in [("noon", sky_at(60.0, 0)), ("dusk", sky_at(4.0, 0)), ("moon", sky_at(-20.0, 2_400))] {
            let f = FarLight::of(&sky);
            for faces in all_faces() {
                for s in [0.02f32, 0.05, 0.1, 0.3, 0.6, 1.0] {
                    for (a, b, c) in [(s, s, s), (s, 1.0, 1.0), (1.0, s, 1.0), (1.0, 1.0, s), (s, 0.0, 0.0), (0.0, s, 0.0), (0.0, 0.0, s)] {
                        let exact = f.lit(faces, a, b, c);
                        let sent = f.lit(faces, share_of(share_q(a)), share_of(share_q(b)), share_of(share_q(c)));
                        for k in 0..3 {
                            assert!((sent[k] - exact[k]).abs() <= 0.02 * exact[k] + 1e-9, "{what} faces {faces:#b} shares {a} {b} {c}: {sent:?} vs {exact:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_sweeps_blend_draws_the_sun_share_between_two_traces() {
        // Latest 200, before it 100, before that 50; traced in an odd sweep.
        let s = Shares { sun: 200, was: 100, older: 50, odd: true, ..Shares::default() };
        let mix = |a: u8, b: u8, w: f32| share_of(a) * (1.0 - w) + share_of(b) * w;
        // None under way: the latest.
        assert_eq!(s.sun_drawn([0.3, 0.0]), share_of(200));
        // An odd sweep under way, this share traced in it: from the trace
        // two before to the one before, by the same weight as all.
        assert_eq!(s.sun_drawn([0.25, 2.0]), mix(50, 100, 0.25));
        // An even one (this share's latest is the sweep before): from the
        // one before to the latest; at the end, the latest.
        assert_eq!(s.sun_drawn([0.25, 1.0]), mix(100, 200, 0.25));
        assert_eq!(s.sun_drawn([1.0, 1.0]), share_of(200));
        // No history: the share as before, at any blend.
        let n = Shares::new(77, 1, 2, PZ, 9);
        for b in [[0.0, 0.0], [0.5, 1.0], [0.5, 2.0], [1.0, 2.0]] { assert_eq!(n.sun_drawn(b), share_of(77)) }
        // The shader's copy gets the blend.
        let f = FarLight { blend: [0.25, 2.0], ..FarLight::of(&sky_at(30.0, 0)) };
        assert_eq!(f.gpu()[5], [0.25, 2.0, 0.0, 0.0]);
    }

    #[test]
    fn the_gpu_copy_holds_the_same_numbers() {
        let f = FarLight::of(&sky_at(30.0, 2_400));
        let g = f.gpu();
        for k in 0..3 { assert_eq!(g[0][k], f.sun[k]); assert_eq!(g[1][k], f.to_sun[k]); assert_eq!(g[2][k], f.sky[k] * SKY_OPEN); assert_eq!(g[3][k], f.moon[k]); assert_eq!(g[4][k], f.to_moon[k]) }
        assert_eq!((g[0][3], g[1][3]), (BOUNCE, TUFT));
        assert_eq!((g[2][3], g[3][3], g[4][3]), (tuft_catch(f.to_sun, true), tuft_catch(f.to_moon, false), SKY_OPEN_TUFT / SKY_OPEN));
    }

    #[test]
    fn a_face_away_from_the_light_or_a_light_below_the_horizon_gives_no_direct_light() {
        assert_eq!(face_cos([0.6, 0.0, 0.8], NX), 0.0);
        assert!((face_cos([0.6, 0.0, 0.8], PX | PZ) - 1.4).abs() < 1e-6);
        assert_eq!(face_cos([0.6, 0.0, -0.1], PX | PZ), 0.0);
        assert_eq!(face_cos([0.6, 0.0, 0.8], PX | POROUS), 0.0);
        assert!((face_cos([0.6, 0.0, 0.8], PX | PZ | POROUS) - TUFT_SUN * 0.8f32.sqrt()).abs() < 1e-6);
        assert_eq!(toward([0.0, 0.0, -1.0]), [0.0, 0.0, 1.0]);
        assert_eq!(toward([1.0, 0.0, -0.2])[2], LOW);
    }
}
