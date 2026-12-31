//! A GPU renderer for the Fractured Valley spike: it turns a
//! [`fv_core::view::View`] into isometric pixel art.
//!
//! How a frame is made:
//! 1. On the CPU, walk the view and pick the cells worth drawing: solid and
//!    porous cells with an open side facing the camera (+x, +y or +z), and air
//!    cells holding smoke or glowing gas. Each becomes one *sprite* instance.
//! 2. Choose an exposure from the light on the visible surfaces, as an eye
//!    adapts: by night it adapts to whatever is lit (firelight), over the
//!    eye's range of about four orders of magnitude, so the ground near a
//!    fire reads and falls off into the dark.
//! 3. On the GPU, draw the sprites into a small native image (one texel per
//!    sprite pixel) with a depth test, so nearer cells cover farther ones
//!    exactly: blocks and tufts first, then smoke blended back to front, then
//!    flames added on top.
//! 4. Blur what is far brighter than the exposure into a bloom image, at
//!    native size (two 11-tap blurs, across then down).
//! 5. Scale the native image up by a whole number, add the bloom, tone-map
//!    it with a filmic curve (by day the fire's core clips to white while
//!    the surroundings keep their shading; by night a firelit highlight
//!    rolls off in its own hue) and draw a dark outline where the world
//!    meets the sky.
//!
//! Living things (WO28, [`Renderer::set_living`]): with wind, grass and leaf
//! tufts sway by whole pixels (more the farther they stand from solid
//! support, in gusts that run downwind); moss, lichen, mould and algae are
//! drawn on the faces they cover, lit like the surface beneath; lying snow
//! (`fv_draw::Snow`) lies on tops open to the sky and over the lower part of
//! grass, in world-fixed patches that thin as it gets shallower (see
//! `snow_here`). Calm air, no covers and no snow draw exactly what was drawn
//! without them.
//!
//! Light is physical: a surface shows as its colour × the light the simulation
//! says reached it, plus any light it gives off, divided by the exposure.
//! Everything here is view only; nothing flows back into the simulation.
//!
//! The light pass (WO28, [`Renderer::set_sky`], light.wgsl, `look.rs`): the
//! sim's sky, read each frame, sets the picture's colour by the sun's
//! height, never its brightness. The sun's share of a face's light takes a
//! warm colour when the sun is low, the shade a cool one; firelight keeps
//! its warmth; the noisy green–magenta tint of the sim's light is dropped
//! (it was the purple-green mottling on shaded stone). By night dim light
//! turns to the dark-adapted eye's blue and is lifted, while the firelit
//! middle keeps its exposure. Behind the world a sky is drawn (zenith to
//! horizon, the sun's glow on its side); haze thickens with distance in
//! metres and a thin mist lies on low ground about sunrise and sunset.
//! Without a sky set, a clear afternoon's is used.

pub mod far_sample;
pub mod globe;
mod figures;
mod held;
mod small_looks;
pub use figures::FigureLook;
pub mod layers;
pub mod overlay;
pub mod weather;
mod look;

use bytemuck::{Pod, Zeroable};
use fv_core::rad::Sky;
use fv_core::view::{Block, View, ViewCell, AIR, FACE_TOP_SHADED, FACE_X, FACE_Y, FACE_Z, POROUS, SOLID};

/// What the camera looks at: the cell at the centre of the image, and how
/// many screen pixels each sprite pixel becomes.
#[derive(Copy, Clone, Debug)]
pub struct Camera {
    pub centre: [i32; 3],
    pub scale: u32,
}

/// Exposure: how much light (W/m², summed over the three bands) shows as
/// "full brightness". Chosen each frame from the scene, or fixed.
#[derive(Copy, Clone, Debug)]
pub struct Exposure {
    /// Which of the *lit* surfaces sets full brightness (0.75 = the
    /// brightest quarter sit at or above the top of the range). Only surfaces
    /// lit by something else count: a burning log's own glow never sets the
    /// exposure, nor do unlit surfaces.
    pub percentile: f32,
    /// The least exposure allowed: the most an eye can adapt to the dark.
    /// Daylit ground is ~100–300 W/m² of visible light; full moonlight is
    /// ~0.002 W/m² (0.1–0.3 lux), which a dark-adapted eye reads well, and
    /// it keeps adapting down to starlight (~0.001 lux). So 0.0003 W/m²
    /// (about 0.1 lux on the ground): a moonlit scene is seen, dimmer
    /// than that goes dark.
    pub min_w_m2: f32,
    /// How quickly the exposure follows the scene, in seconds of simulated
    /// time (an eye takes about a second).
    pub adapt_seconds: f32,
    /// The most the exposure may change per second of simulated time, as a
    /// factor (so a sudden flare can't swing it from one frame to the next).
    pub max_rate: f32,
    /// At night the camera holds this many times more exposure than the lit
    /// surfaces alone would ask for (1 = adapt fully, as an eye near a fire
    /// does; more keeps firelit ground dimmer than the eye would see it).
    pub night_hold: f32,
    /// The sky's own light (sun + sky, W/m²), if the caller knows it. Then
    /// day or night is read from it; if not, it is guessed from the scene.
    pub sky_w_m2: Option<f32>,
    /// Use this exposure instead of choosing one.
    pub fixed: Option<f32>,
    /// Night adaptation (view only, off by default; the sim is untouched),
    /// so a camp by moonlight, dusk or a fire still reads, dark and
    /// blue-grey. When most of what is seen gets far less light than the
    /// exposure (the moonlit ground round a fire), the tone curve below the
    /// exposure flattens until the scene's middle surface (the median of
    /// all those seen that get any of the sim's light, eased like the
    /// exposure) shows about as a moonlit scene's does; the eye goes on
    /// adapting below `min_w_m2`, down to the dimmest light that counts as
    /// lit; and, as the sim's moon and dusk light arrive in sparse packets,
    /// every surface under open sky is drawn with at least half what the
    /// open sky gives a top on average (in the sky's colour, at most 2 % of
    /// the exposure; none on a moonless night, none under a roof). The
    /// exposure and anything at or above it (the fire's bright core, the
    /// flames, bloom) are as without it; firelit ground below the exposure
    /// goes through the flatter curve too, so a fire's light reaches
    /// visibly farther. Night's colours still go by the light itself,
    /// except that the sim's firelight keeps its warmth however dim (on the
    /// ground and on people by the fire), and figures under open sky get
    /// the same fill as the ground. By day it changes nothing. [`Stats::adapted`] says when it lifts.
    pub adapt: bool,
}

impl Default for Exposure {
    fn default() -> Self { Exposure { percentile: 0.75, min_w_m2: 0.0003, adapt_seconds: 1.0, max_rate: 4.0, night_hold: 1.0, sky_w_m2: None, fixed: None, adapt: true } }
}

/// Night adaptation ([`Exposure::adapt`]): the surface that stands for the
/// scene's middle (a percentile of all those seen that get any light, so a
/// fire's bright few don't count; how it shows is look.rs's), and the least
/// exposure the eye goes down to (W/m²; `Exposure::min_w_m2` otherwise).
const ADAPT_PERCENTILE: f32 = 0.5;
const ADAPT_MIN_W_M2: f32 = LIT_MIN;
/// The share of the open sky's mean light every surface under it gets at
/// least, by night (`night_fill`), and the most that may be, as a share of
/// the exposure.
const ADAPT_FILL: f32 = 0.5;
const ADAPT_FILL_MAX: f32 = 0.02;
/// The night fill's colour: fv-core's skylight (red 15, green 17, blue 23
/// of 55), as shares of the light.
const SKY_BANDS: [f32; 3] = [15.0 / 55.0, 17.0 / 55.0, 23.0 / 55.0];

/// Luminance of open ground (cd/m²) per W/m² of visible light on it:
/// 110 lm/W (daylight's luminous efficacy, fv-core's twilight.rs has
/// 106–132 for the sun's and the sky's bands) × a reflectance of 0.2 ÷ π.
const CD_M2_PER_W_M2: f32 = 110.0 * 0.2 / std::f32::consts::PI;
/// The display's adaptation luminance (cd/m²): half a 100 cd/m² screen.
const DISPLAY_ADAPT_CD_M2: f32 = 50.0;

/// How much more exposure than the scene's key the eye takes, so a dim
/// scene is drawn dimmer than a bright one (the eye adapts only partly): a
/// just-visible step on a large shape in the world drawn as one on the
/// display, so the key shows at `ΔB(display) / ΔB(world) × world`, where
/// ΔB = B·C∞ ([`large_contrast`], Crumey 2014). In daylight (Weber's law,
/// above 0.354 cd/m²) it is 1; it never falls as the light does, so the
/// land never brightens as the sun sets; big shapes are seen at far lower
/// light than small spots, so a moonlit field reads and starlight is dim,
/// not black (the night look the owner chose, "C", 27 Dec 2026).
pub fn partial_adaptation(key_w_m2: f32) -> f32 {
    let world = (key_w_m2 * CD_M2_PER_W_M2).max(1e-6);
    (large_contrast(world) / large_contrast(DISPLAY_ADAPT_CD_M2)).max(1.0)
}

/// The least contrast (ΔB/B) at which a large shape (over about 6°, where
/// the threshold stops falling with size) shows against a background of
/// `b` cd/m²: Crumey, "Human contrast threshold and astronomical
/// visibility" (MNRAS 442, 2600, 2014), eqs. 35–38, fitted to Blackwell's
/// (1946) 90 000 observations of discs up to 6°: by night (below 0.354
/// cd/m²) k₁·B^(−1/4) + k₂, k₁ = 7.633×10⁻³, k₂ = −7.174×10⁻³; above it
/// Weber's 2.72×10⁻³; held below 10⁻⁵ cd/m², the fit's lowest (eq. 52).
/// Big things are seen at far lower light than small spots (spatial
/// summation), so a moonlit field reads, and starlight is dim, not black.
fn large_contrast(b: f32) -> f32 {
    let b = b.max(1e-5);
    if b >= 0.354 { 2.72e-3 } else { 7.633e-3 * b.powf(-0.25) - 7.174e-3 }
}

/// Simulated seconds per tick (fv-core ticks are 50 ms).
const TICK_SECONDS: f32 = 0.05;
/// A surface counts as lit above this (W/m²): a tenth of the darkest the
/// eye adapts to (`Exposure::min_w_m2`'s default).
const LIT_MIN: f32 = 1.4e-7;
/// Whether the eye adapted to the night alone draws the land beside a fire
/// (light.wgsl `shown`). Off (WO28, 30 Dec 2026): its exposure holds now,
/// to 4 figures over 60 played frames, but with it on the starlit land
/// beside a campfire still steps more than 5 % from one frame to the next
/// 7 times in 59 (by one or two 8-bit levels, at 13.5 to 15.3) against 3
/// with it off. On again when it steps no more than off does.
const NIGHT_EYE: bool = false;
/// A surface giving off more than this (W) is its own light source and is
/// left out of the exposure.
const SELF_LIT_W: f32 = 0.005;

/// The colour grade applied to substance colours (in sRGB, before light):
/// a little desaturation and a warm haze, as in the TypeScript sandbox.
#[derive(Copy, Clone, Debug)]
pub struct Grade {
    pub desaturate: f32,
    pub haze: f32,
    pub haze_colour: [f32; 3],
}

impl Default for Grade {
    fn default() -> Self { Grade { desaturate: 0.15, haze: 0.08, haze_colour: [0x9a as f32, 0x94 as f32, 0x80 as f32] } }
}

/// Charred wood and grass (sRGB).
const CHAR: [u8; 3] = [0x26, 0x1d, 0x1a];
/// Ash (sRGB).
const ASH: [u8; 3] = [0x8a, 0x86, 0x80];

/// Smoke optics, per mg/L of gas through one 10 cm cell (optical depth).
/// The simulation's light uses 0.1 for soot (1 m²/g) and 0.015 for drops
/// (see `gas_tau_sim`). Real soot is darker still (~8.7 m²/g → 0.87), so
/// drawn soot sits between the two. Mist is drawn about half as thick as the
/// simulation's light sees it, so steam reads as wisps rather than walls.
const SOOT_TAU: f32 = 0.25;
const MIST_TAU: f32 = 0.008;
/// How much light soot and mist send back (their albedo, linear).
const SOOT_ALBEDO: f32 = 0.06;
const MIST_ALBEDO: f32 = 0.85;
/// Thinner smoke than this (optical depth) isn't drawn.
const SMOKE_MIN_TAU: f32 = 0.03;
/// A glowing gas cell's light as an equivalent exitance: glow (W) spread over
/// the area a 10 cm cube shows the camera (√3 × 0.01 m²), × π/(4π) for an
/// even glow in all directions → W / (4 × 0.0173 m²).
const FLAME_W_TO_W_M2: f32 = 1.0 / (4.0 * 0.0173);
/// How many times the light is averaged with its neighbours (see `smooth`).
const SMOOTH_PASSES: usize = 2;
/// Despeckling: a cell may hold this many times its neighbours' mean light…
const SPECKLE_RATIO: f32 = 3.0;
/// …or this share of the exposure, whichever is more.
const SPECKLE_FLOOR: f32 = 0.05;
/// Firelight's reach (`fire_field`): full within `FIRE_FULL` cells (2.5 m)
/// of a column holding something glowing, fading smoothly to nothing at
/// `FIRE_REACH` (5 m). There the sparse packets of the fire's light are
/// pooled in rings `FIRE_RING` cells wide round it (`keep_firelight`).
const FIRE_FULL: f32 = 25.0;
const FIRE_REACH: usize = 50;
const FIRE_RING: f32 = 2.0;
/// What stands this close to a fire (cells: its own logs and hearth
/// stones), lower than its flames 0.4 m up, doesn't shadow its light
/// (`fire_sees`, figures.rs `fire_seen`).
const FIRE_NEAR_CLEAR: f32 = 3.0;
/// At night, near a fire, the light of every cell further than
/// `FIRE_CORE` cells (1.2 m) from it, and of any nearer one dimmer than
/// `FIRE_POOL_BELOW` times the despeckling floor, is pooled
/// (`keep_firelight`): there the fire's light arrives as single packets
/// (one band each, many times the floor), which `despeckle` lets through
/// where two land side by side, and which would show as warm specks. The
/// fire's own middle is far brighter and stays as it is.
const FIRE_CORE: f32 = 12.0;
const FIRE_POOL_BELOW: f32 = 10.0;
/// The fewest cells of a class in a ring for its mean to stand for the
/// sky's light there (`keep_firelight`).
const SKY_RING_CELLS: usize = 8;
/// The colour of the light is averaged wider still.
const COLOUR_SMOOTH_PASSES: usize = 6;
/// Gas catches light more rarely, so its light is averaged wider.
const GAS_SMOOTH_PASSES: usize = 4;
/// How many times a glow's colour is averaged with its neighbours'.
const GLOW_SMOOTH_PASSES: usize = 2;
/// Gas glowing less than this (W) isn't drawn as flame.
const FLAME_MIN_W: f32 = 0.005;

/// Surface pattern per substance id (see `shader.wgsl`): 0 plain, 1 stone
/// blocks, 2 wood grain, 3 soil, 4 grass, 5 leaves, 6 metal. Ids follow
/// `fv_core::substance` (none, stone, soil, grass, leaves, wood, brick,
/// mortar, iron, ore, kindling, moss).
const PATTERN: [u8; 12] = [0, 1, 3, 4, 5, 2, 0, 0, 6, 1, 0, 0];

// Flag bits shared with the shader.
const OPEN_X: i32 = 1;
const OPEN_Y: i32 = 2;
const OPEN_Z: i32 = 4;
const TOP_AO: i32 = 8;
const LEDGE: i32 = 16;
const SECTION_X: i32 = 32;
const SECTION_Y: i32 = 64;
/// Open water lies on this top face (light.w = its surface reflectance).
const WET: i32 = 128;
/// The water's far edge: dry ground just behind it on −x / −y (bits 24, 25;
/// bits 16–23 hold a block's size).
const WET_RIM_X: i32 = 1 << 24;
const WET_RIM_Y: i32 = 1 << 25;
/// A cell of standing water (a pond's surface, or its side where the box
/// cuts it): glow.rgb = the bed seen through it, glow.w = how much of the
/// bed shows; bits 27–29 = how many cells below the surface it is.
const WATER: i32 = 1 << 26;
const WATER_DEPTH_SHIFT: i32 = 27;
/// A solid partly gone (eaten, rotted or burnt away) with nothing on top of
/// it: drawn smaller, as much smaller as `albedo.w` (what's left) says (see
/// `fs_block`). Only below `SHRINK_BELOW` left; a full cell draws as ever.
const SHRINK: i32 = 1 << 30;
/// A gentle step in natural ground (see `gentle_step`): the +x / +y face is
/// a riser one cell high, drawn close to the ground's top colour (in
/// `mirror.rgb`), not as a dark edge; on a tuft, the step is under it and
/// its base fills in over that side. Bits 27, 28: only on dry cells that
/// aren't water, where those bits are a water cell's depth.
const SOFT_X: i32 = 1 << 27;
const SOFT_Y: i32 = 1 << 28;
/// A tuft of twigs (kindling or wood, no plant look: a bare crown's), thin
/// as it grows, not turf eaten or rotted almost away: its corner pixels
/// stay, as they are most of what shows of it (see `tuft_colour`).
const GROWN_THIN: i32 = 1 << 29;
/// How far within a fire's reach (`FireField::weight`, 0 … 15 in bits
/// 12–15; patterns take bits 8–11): there the sim's firelight keeps its
/// warmth to an eye adapted to the night (light.wgsl `shown`).
const FIRE_NEAR_SHIFT: i32 = 12;

/// The share of the picture a fire's pool fills from which the eye keys on
/// it wholly (`choose_exposure`): a campfire's pool seen across a few
/// metres of ground round it.
const POOL_KEYS: f32 = 0.03;

/// 0 … 1 eased (smoothstep), clamped.
fn smooth01(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
/// Loose, natural ground whose one-cell steps are drawn soft: soil, turf,
/// leaf litter. Rock, wood and anything built keep hard edges.
fn natural(substance: u8) -> bool {
    use fv_core::substance::{GRASS, LEAVES, SOIL};
    matches!(substance, SOIL | GRASS | LEAVES)
}

/// Slope shading on natural ground's tops (view only). Ground built of
/// 10 cm steps has flat tops everywhere, so once its steps draw soft (see
/// `SOFT_X`) a hill would read as a flat lawn. Its top faces are shaded by
/// the slope of the ground around them instead: the heights of the columns
/// nearby are compared over a window (about 3.5 m across), so a
/// staircase reads as one smooth slope, and ground facing the light is a
/// little brighter, ground facing away a little darker, up to
/// ±`RELIEF_MAX`. The light is the view's own fixed one, from the screen's
/// left and a little above, as the side faces' shading has it
/// (`FACE_SHADE` in shader.wgsl: +x faces, turned away, darkest; +y faces
/// lighter), whatever the sky: it is for reading the land's shape, like a
/// map's hill shading, and so holds still as the sun moves; mostly from the
/// side, so land falling toward the camera only darkens a little. Flat
/// ground is unchanged. Near cells only: coarse blocks take none, and it
/// fades out toward them (see `build`). The factor goes to the shader in
/// `mirror.w` of a dry top (0: none).
const RELIEF_TOWARD_LIGHT: [f32; 2] = [-0.949, 0.316];
/// Brightness change per unit of slope (rise over run) toward the light,
/// before the soft limit: a 1-in-8 slope, about 13 %.
const RELIEF_GAIN: f32 = 1.2;
const RELIEF_MAX: f32 = 0.15;
/// Beside coarse blocks, it fades out over this many cells to the box's sides.
const RELIEF_FADE_CELLS: f32 = 16.0;

/// The slope shading factor (1 ± `RELIEF_MAX`) for every column of an
/// `nx` × `ny` grid of ground heights (in cells; `i32::MIN` where there's no
/// natural ground on top). The slope is the mean rise from column to
/// column over a window, smoothed twice (boxes `RELIEF_BOXES` cells out
/// from the centre, about 3.5 m across in all): wider than the treads of
/// a gentle staircase, so it reads as one smooth slope. Rises of more than
/// one cell are left out: a wall, pit or bank's hard edge, not the slope of
/// the ground it stands on. Exactly 1 on flat ground.
fn relief(heights: &[i32], nx: usize, ny: usize) -> Vec<f32> {
    let mut out = vec![1.0f32; nx * ny];
    if nx == 0 || ny == 0 { return out }
    let mut g = [vec![0.0f64; nx * ny], vec![0.0f64; nx * ny]];
    let mut m = [vec![0.0f64; nx * ny], vec![0.0f64; nx * ny]];
    for y in 0..ny { for x in 0..nx {
        let i = y * nx + x;
        let h = heights[i];
        if h == i32::MIN { continue }
        for (a, (xn, yn)) in [(x + 1, y), (x, y + 1)].into_iter().enumerate() {
            if xn >= nx || yn >= ny { continue }
            let hn = heights[yn * nx + xn];
            if hn == i32::MIN || (hn - h).abs() > 1 { continue }
            g[a][i] = (hn - h) as f64;
            m[a][i] = 1.0;
        }
    } }
    for a in 0..2 {
        for &r in &RELIEF_BOXES {
            let (v, n) = box_mean(&g[a], &m[a], nx, ny, r);
            g[a] = v;
            m[a] = n.iter().map(|&c| if c > 0.0 { 1.0 } else { 0.0 }).collect();
        }
    }
    for i in 0..nx * ny {
        if heights[i] == i32::MIN { continue }
        // Downhill toward the light faces it.
        let facing = -(g[0][i] as f32 * RELIEF_TOWARD_LIGHT[0] + g[1][i] as f32 * RELIEF_TOWARD_LIGHT[1]);
        out[i] = 1.0 + RELIEF_MAX * (RELIEF_GAIN * facing / RELIEF_MAX).tanh();
    }
    out
}

/// The slope's two smoothings: boxes this many cells out from the centre.
const RELIEF_BOXES: [usize; 2] = [10, 7];

/// The mean of `v` where `m` is 1, over the (2 `r` + 1)² box round each
/// place (0 where none is), and how many there were.
fn box_mean(v: &[f64], m: &[f64], nx: usize, ny: usize, r: usize) -> (Vec<f64>, Vec<f64>) {
    // Along x, then along y, with running sums of value and count.
    let pass = |src: &[f64], len: usize, stride: usize, lines: usize, step: usize| -> Vec<f64> {
        let mut out = vec![0.0f64; src.len()];
        for l in 0..lines {
            let at = |k: usize| l * step + k * stride;
            let mut sum = 0.0;
            for k in 0..r.min(len) { sum += src[at(k)] }
            for k in 0..len {
                if k + r < len { sum += src[at(k + r)] }
                if k > r { sum -= src[at(k - r - 1)] }
                out[at(k)] = sum;
            }
        }
        out
    };
    let vm: Vec<f64> = v.iter().zip(m).map(|(a, b)| a * b).collect();
    let sum = pass(&pass(&vm, nx, 1, ny, nx), ny, nx, nx, 1);
    let count = pass(&pass(m, nx, 1, ny, nx), ny, nx, nx, 1);
    let mean = sum.iter().zip(&count).map(|(s, c)| if *c > 0.5 { s / c } else { 0.0 }).collect();
    (mean, count)
}

/// A slope shading factor as `mirror.w` carries it: 0 for none (flat).
fn relief_w(f: f32) -> f32 { if (f - 1.0).abs() < 1e-3 { 0.0 } else { f } }

/// Cells with less than this left (of 255) are drawn smaller: 7/8 full,
/// the shader's first step down.
const SHRINK_BELOW: u8 = 224;

/// Whether a solid cell is drawn smaller: something is gone from it and
/// nothing lies on it (`above`: the kind of the cell on top, if any). A cell
/// carrying a solid stays full size, and so does one under a tuft, which
/// would otherwise float (view only).
fn shrinks(c: &ViewCell, above: Option<u8>) -> bool {
    c.kind == SOLID && c.left < SHRINK_BELOW && above.map_or(true, |k| k == AIR)
}

/// Water's refractive index for visible light.
const WATER_N: f32 = 1.333;
/// The camera looks down on top faces at atan(½) above the horizon (2:1
/// pixel dimetric), so at this angle from their normal, in radians.
const VIEW_INCIDENCE: f32 = 1.107; // 63.4°
/// A film this thin (mm) or thicker shows fully wet; thinner fades out.
const WET_FILM_MM: f32 = 0.02;
/// How much brighter the sky is low down, where a pond seen from the
/// camera mirrors it, than on average over the dome (view only).
const HORIZON_SKY: f32 = 2.0;
/// Pond water isn't pure: silt and plankton scatter and absorb, so the bed
/// fades out within a few tens of cm (a Secchi depth of about 0.5 m, a
/// still lowland pond). Per metre of path, on top of the water's own.
const POND_TURBIDITY_PER_M: f32 = 4.0;
/// What deep pond water itself sends back (linear albedo, view only): a dark
/// green-teal, and the lighter tone it has over a shallow bed.
const POND_DEEP: [f32; 3] = [0.014, 0.045, 0.052];
const POND_SHALLOW: [f32; 3] = [0.045, 0.095, 0.085];

/// One sprite as the GPU sees it.
#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable, Debug)]
struct Sprite {
    /// x, y, z and flags (bits 0–7 see above; bits 8–15 the surface pattern).
    cell: [i32; 4],
    /// Linear colour; w = how much solid is there to draw (blocks: left;
    /// tufts: against a full cell, see `shown_left`) or the
    /// optical depth (smoke).
    albedo: [f32; 4],
    /// Light arriving, W/m² per band.
    light: [f32; 4],
    /// Light given off as W/m² of surface per band; w = total glow in W.
    /// (Standing water, which doesn't glow: the bed seen through it, see
    /// `WATER`.)
    glow: [f32; 4],
    /// Open water on the top face: the light its surface mirrors toward the
    /// camera (W/m² per band, as if it were light arriving); w = the
    /// surface's reflectance. (Dry: rgb = a gentle riser's colour, see
    /// `SOFT_X`; w = natural ground's slope shading, see `relief`.)
    mirror: [f32; 4],
    /// Living things on this cell (WO28, view only; all 0 without wind or
    /// covers, which draws exactly what was drawn before):
    /// x = sway: how far the tuft stands from solid support, in cells
    /// through porous cells (1 = on the ground, up to `SWAY_CAP`), 0 = still;
    /// on a solid cell with fur, the coat's colour (`CellCovers`);
    /// y, z, w = a cover on the top, +y and +x face (the faces the shader
    /// calls 0, 1, 2), packed by `pack_cover`, 0 = bare.
    living: [u32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct Globals {
    origin: [i32; 2],
    native_size: [u32; 2],
    out_size: [u32; 2],
    scale: u32,
    tick: u32,
    inv_exposure: f32,
    day: f32,
    depth_div: f32,
    encode_srgb: u32,
    outline: [f32; 4],
    light_curve: f32,
    depth_off: f32,
    /// The world's far x and y edges in the drawn view's cells (0: none),
    /// where its sides are cut through the ground.
    section: [i32; 2],
    /// The wind for swaying foliage: x, y (m/s), gust (0 … 1), and the time
    /// in seconds (wrapping hourly) its waves run on.
    wind: [f32; 4],
    /// The light pass: colours from the sun's height (light.wgsl `Look`).
    look: look::Look,
    /// The sky's light on far land lit by shares (light.wgsl `Far`).
    far: [[f32; 4]; 6],
}

/// The sprites of one frame, sorted into the passes that draw them.
#[derive(Default)]
struct Frame {
    /// Solid blocks, then porous tufts.
    blocks: Vec<Sprite>,
    tufts: Vec<Sprite>,
    /// Smoke, far to near.
    smoke: Vec<Sprite>,
    flames: Vec<Sprite>,
    /// Living trees' twigs and branches, half a stick per sprite (see
    /// `twig_sprites`), drawn after the blocks, tufts and figures.
    twigs: Vec<Sprite>,
    /// Light on visible surfaces lit from outside (summed bands, cells that
    /// glow themselves left out), for the exposure.
    lit_light: Vec<f32>,
    /// Of each such, the night sky's light on it (its light times its sky
    /// share), where the view gives the shares: what the night's own
    /// exposure goes by beside a fire.
    night_lit: Vec<f32>,
    /// Light on every visible top face that doesn't glow, lit or not, for
    /// telling day from night.
    top_light: Vec<f32>,
    /// With night adaptation: the light drawn on every visible surface that
    /// doesn't glow, isn't lit by a fire more than by the sky, and gets any
    /// light at all, however little (the sim's moonlit or twilit ground
    /// often gets less than counts as lit), and where it is.
    seen_light: Vec<(f32, [i32; 3])>,
    /// By night, the light on visible tops well within a fire's reach
    /// (its pool), for an eye that adapts to the fire whatever else is in
    /// view.
    fire_light: Vec<(f32, [i32; 3])>,
    /// The night fill on a top under open sky (summed bands, W/m²).
    night_fill: f32,
    /// The night fill per band (W/m²), for figures under open sky.
    fill: [f32; 3],
    /// By night, each glowing column as a light (world cells, W), for the
    /// figures' firelit side.
    fires: Vec<([f32; 3], [f32; 3])>,
    /// The sky open water mirrors.
    sky: [f32; 3],
    /// The mean light on the seen surfaces (lights falling pieces and
    /// figures far from any surface).
    mean_light: [f32; 3],
    /// The smoothed light on each seen surface cell, by cell index (sorted),
    /// for lighting figures: a single cell's own light is a few random
    /// packets, often none at all under moonlight.
    surface_light: Vec<(usize, [f32; 3])>,
    /// The night sky's share of each one's light (as `surface_light`).
    surface_sky: Vec<(usize, [f32; 3])>,
    /// The lowest open top of solid ground seen (world z of the face,
    /// cells), where a low mist lies; None if no such face was drawn.
    floor_z: Option<i32>,
}

/// Counts from the last frame, for logging.
#[derive(Copy, Clone, Debug, Default)]
pub struct Stats {
    pub blocks: usize,
    pub tufts: usize,
    pub smoke: usize,
    pub flames: usize,
    /// Half sticks of living trees' twigs drawn (see `Living::twigs`).
    pub twigs: usize,
    pub exposure: f32,
    /// Living figures drawn, their bones (and ground shadows), and the CPU
    /// time spent making them, µs (0 on the web).
    pub figures: usize,
    pub bones: usize,
    pub figure_cpu_us: f32,
    /// The sprites were the last frame's, kept under the same frame key.
    pub kept_sprites: bool,
    /// CPU time spent making the dense cells' sprites this frame, µs (0 on
    /// the web, and when they were kept).
    pub sprite_cpu_us: f32,
    /// Night adaptation ([`Exposure::adapt`]) lifted this frame's dim light
    /// (for a caption's "exposure adapted").
    pub adapted: bool,
    /// The tone curve used below the exposure this frame: `light_curve`,
    /// or less when adapted.
    pub dim_curve: f32,
    /// How far the eye's adjustments to a fire in view have come on (0 …
    /// 1): eased as one comes into view and leaves it.
    pub fire_eye: f32,
    /// How much of the picture a fire's pool fills (its tops well within
    /// reach, as drawn), and so how far the eye keys on it (0 … 1).
    pub fire_pool: f32,
    /// The pool's weight this frame before easing: how much of the picture
    /// it fills now.
    pub fire_pool_now: f32,
    /// The least light (W/m², summed bands) a top under open sky is drawn
    /// with by night when adapted (0: none, as on a moonless night).
    pub night_fill: f32,
    /// By a fire, how much brighter the night's own light shows to an eye
    /// adapted to the night alone (1 without one; `Look::set_night_ratio`).
    pub night_eye: f32,
    /// And the exposure that eye goes to this frame (W/m², summed bands):
    /// what the night sky's light alone would give (0 with no fire, or no
    /// night of its own to see).
    pub night_exposure: f32,
    /// The low sky's colour this frame, as the shaders get it (before the
    /// tone curve): what figures' backs catch at dusk.
    pub low_sky: [f32; 3],
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    width: u32,
    height: u32,
    out_format: wgpu::TextureFormat,
    globals: wgpu::Buffer,
    sprite_group: wgpu::BindGroup,
    composite_layout: wgpu::BindGroupLayout,
    block_pipe: wgpu::RenderPipeline,
    tuft_pipe: wgpu::RenderPipeline,
    twig_pipe: wgpu::RenderPipeline,
    smoke_pipe: wgpu::RenderPipeline,
    flame_pipe: wgpu::RenderPipeline,
    composite_pipe: wgpu::RenderPipeline,
    /// The bloom's two blurs at native size (across, then down).
    bloom_across_pipe: wgpu::RenderPipeline,
    bloom_down_pipe: wgpu::RenderPipeline,
    /// The native image and its depth, rebuilt when the scale changes.
    native: Option<Native>,
    instances: Option<(wgpu::Buffer, u64)>,
    /// The last versioned view's coarse blocks, as sprites on the GPU.
    block_cache: Option<BlockCache>,
    /// Coarse blocks kept by group instead ([`Renderer::set_block_group`]).
    block_groups: Option<BlockGroups>,
    /// The world's far x and y edges, as drawn ([`Renderer::set_world_box`]).
    world_box: Option<[i32; 2]>,
    /// Headless only: the image we draw into and read back.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    target: Option<wgpu::Texture>,
    /// The eased exposure and day-ness, and the tick they were set at.
    current_exposure: Option<f32>,
    current_day: f32,
    /// The eased middle lit surface's light, for night adaptation.
    current_middle: Option<f32>,
    /// The exposure the eye would have with no fire in view (eased as the
    /// exposure), while one is: what its adjustments to the fire never
    /// show the land beyond the fire brighter than (`look::adapted_curve`).
    current_plain: Option<f32>,
    /// The exposure an eye adapted to the night alone would have by a fire
    /// (eased as the exposure is), None without one.
    current_night: Option<f32>,
    /// What that eye's exposure goes to this frame, before easing (0: no
    /// fire, or no night of its own to see).
    night_target: f32,
    /// How far the eye keys on a fire's pool this frame (`Stats::fire_pool`).
    fire_pool: f32,
    /// What `fire_pool` eases toward this frame.
    fire_pool_now: f32,
    /// How far the eye's adjustments to a fire have come on (0 … 1).
    adapt_w: f32,
    /// How much dimmer than by day the eye shows its key, for the sky
    /// drawn behind the land (look.rs `look`, `dim`).
    eye_dim: f32,
    /// The cloud last read from the sun's beam, for the twilight while the
    /// sun is still up (look.rs `twilight_cover`).
    held_cover: Option<f32>,
    last_tick: u64,
    /// The firelight on each surface, kept over ticks (`FireHist`).
    fire_hist: FireHist,
    pub exposure: Exposure,
    /// The night (`look::nightness`) from which a fire's light is kept over
    /// ticks (`FIRE_KEPT_FROM`); above 1, never: drawn as it arrives, as
    /// through dusk (tests, beside it).
    pub fire_kept_from: f32,
    pub grade: Grade,
    /// Tone curve on light: a surface shows as (light / exposure) ^ this.
    /// 1 is linear; lower lifts shadows and tames highlights, by day and by
    /// night (where the eye has adapted to the firelight).
    pub light_curve: f32,
    /// Diffuse skylight (W/m², all bands), for what water surfaces mirror.
    /// Unset: the scene's average light stands in.
    pub sky_light_w_m2: Option<f32>,
    pub stats: Stats,
    /// Living things to draw beside the view's cells (WO28), set with
    /// [`Renderer::set_living`]. Empty draws exactly what the renderer drew
    /// before them. View only: nothing flows back into the simulation.
    living: fv_draw::Living,
    /// Seconds of simulated time past the view's tick, for frames drawn
    /// between ticks (0 … 0.05): foliage keeps swaying smoothly. View only.
    pub time_offset_s: f32,
    /// The pipelines that draw the living figures.
    figures: figures::Figures,
    /// Figures smaller than this many native pixels across are drawn
    /// scaled up to it about where they stand, so a small bird in a wide
    /// view still shows (0: true size).
    pub min_figure_px: f32,
    /// How figures are drawn ([`Renderer::set_figure_look`]).
    figure_look: FigureLook,
    /// Bone radii by figure id ([`Renderer::set_figure_radii`]); empty
    /// costs nothing.
    figure_radii: std::collections::HashMap<u64, Vec<(f32, f32)>>,
    /// Step a small animal on the move from pose to pose, some twelve a
    /// second, instead of moving it smoothly (off by default: the owner
    /// likes smooth better, 24 Dec 2026). Still ones have their drawn
    /// pictures either way, in the art-pixel looks. See the `held` module.
    pub hold_poses: bool,
    /// The caller's key for the view drawn (see [`Renderer::set_frame_key`]),
    /// the last frame's sprites made under it, and the key of the sprites
    /// now in the instance buffer.
    frame_key: Option<u64>,
    frame_cache: Option<(u64, Frame)>,
    uploaded: Option<u64>,
    /// The sim's sky, which the picture's colours follow ([`Renderer::set_sky`]).
    sky: Sky,
    /// How the far land's sun shares are drawn (`fv_draw::far_light::FarLight::blend`).
    far_blend: [f32; 2],
    /// Draws the sky behind the world.
    sky_pipe: wgpu::RenderPipeline,
}

struct Native {
    size: [u32; 2],
    colour: wgpu::TextureView,
    /// Flames' light, added up linearly; the last pass puts the sum through
    /// the same tone curve as reflected light.
    flames: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// The depth (as the depth buffer's, 0 … 1) of the block or tuft
    /// surface each pixel shows: on a block's face, the point under the
    /// pixel, where the depth buffer has one key for the whole sprite.
    /// Figures test against both.
    surface: wgpu::TextureView,
    /// The bloom blurred across, then down (the finished bloom).
    bloom_across: wgpu::TextureView,
    bloom: wgpu::TextureView,
    /// Bind groups for the bloom's two blurs and the final pass, which
    /// differ only in the image they read at binding 3.
    across_group: wgpu::BindGroup,
    down_group: wgpu::BindGroup,
    group: wgpu::BindGroup,
}

const NATIVE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Packed surface depth (shader.wgsl `pack_depth`): RGBA8, which every
/// WebGL2 device can draw to (R32Float needs EXT_color_buffer_float).
const SURFACE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

impl Renderer {
    /// A renderer on a device the caller already has (e.g. a web page's
    /// canvas device). It draws `width`×`height` images in `out_format`.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, width: u32, height: u32, out_format: wgpu::TextureFormat) -> Renderer {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fv-render"),
            // (Snow's lengths are metres: the cell size goes in as figures.rs's K.)
            source: wgpu::ShaderSource::Wgsl(concat!(include_str!("light.wgsl"), include_str!("shader.wgsl")).replace("const SNOW_K: f32 = 1.0;", &format!("const SNOW_K: f32 = {:?};", figures::K)).into()),
        });
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_entry = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let sprite_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("sprites"), entries: &[uniform_entry] });
        let composite_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("composite"),
            entries: &[uniform_entry, wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                count: None,
            }, wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                count: None,
            }, wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                count: None,
            }],
        });
        let sprite_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sprites"),
            layout: &sprite_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() }],
        });
        let sprite_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&sprite_layout)], immediate_size: 0 });
        let composite_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&composite_layout)], immediate_size: 0 });

        let attrs = wgpu::vertex_attr_array![0 => Sint32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Uint32x4];
        let instance_layout = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Sprite>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &attrs };
        // The three ways a sprite pass treats colour and depth.
        let opaque = (None, true);
        let over = (Some(wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
            // Keep the coverage mark of what's underneath (it drives the outline).
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        }), false);
        let add = (Some(wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        }), false);
        // Blocks and tufts also write the depth of the surface each pixel
        // shows, for the figures (`Native::surface`); smoke and flames,
        // blended, draw into the colour alone, in passes of their own
        // (WebGL2 can't blend one target and not another).
        let sprite_pipe_from = |vertex: &str, entry: &str, (blend, write): (Option<wgpu::BlendState>, bool), surface: bool, surface_mask: wgpu::ColorWrites| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&sprite_pl),
                vertex: wgpu::VertexState { module: &module, entry_point: Some(vertex), compilation_options: Default::default(), buffers: &[Some(instance_layout.clone())] },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[
                        Some(wgpu::ColorTargetState { format: NATIVE_FORMAT, blend, write_mask: wgpu::ColorWrites::ALL }),
                        surface.then_some(wgpu::ColorTargetState { format: SURFACE_FORMAT, blend, write_mask: surface_mask }),
                    ][..1 + surface as usize],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let sprite_pipe = |entry: &str, mode: (Option<wgpu::BlendState>, bool), surface: bool| sprite_pipe_from("vs_sprite", entry, mode, surface, wgpu::ColorWrites::ALL);
        let block_pipe = sprite_pipe("fs_block", opaque, true);
        // Twigs: their own quad round a cell's middle (shader.wgsl
        // `vs_twig`), drawn after the figures, blended over what is behind
        // them, depth tested but not written (a faint twig mustn't cut a
        // figure, smoke or flames behind it out of the picture), into the
        // colour alone, in the smoke's pass.
        // (Its alpha: the greater of its cover and what was there, the
        // outline's mark, see `fs_composite`.)
        let twig_blend = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Max },
        };
        let twig_pipe = sprite_pipe_from("vs_twig", "fs_twig", (Some(twig_blend), false), false, wgpu::ColorWrites::ALL);
        let tuft_pipe = sprite_pipe("fs_tuft", opaque, true);
        let smoke_pipe = sprite_pipe("fs_smoke", over, false);
        let flame_pipe = sprite_pipe("fs_flame", add, false);
        let full_pipe = |entry: &str, format: wgpu::TextureFormat| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(entry),
            layout: Some(&composite_pl),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        // The sky, drawn first in the sprites' pass under everything: no
        // depth, and no surface for the figures.
        let sky_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fs_sky"),
            layout: Some(&sprite_pl),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH_FORMAT, depth_write_enabled: Some(false), depth_compare: Some(wgpu::CompareFunction::Always), stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_sky"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState { format: NATIVE_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                    Some(wgpu::ColorTargetState { format: SURFACE_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                ],
            }),
            multiview_mask: None,
            cache: None,
        });
        let composite_pipe = full_pipe("fs_composite", out_format);
        let bloom_across_pipe = full_pipe("fs_bloom_across", NATIVE_FORMAT);
        let bloom_down_pipe = full_pipe("fs_bloom_down", NATIVE_FORMAT);
        let figures = figures::Figures::new(&device, &globals);
        Renderer {
            device, queue, width, height, out_format, globals, sprite_group, composite_layout,
            block_pipe, tuft_pipe, twig_pipe, smoke_pipe, flame_pipe, composite_pipe, bloom_across_pipe, bloom_down_pipe,
            native: None, instances: None, block_cache: None, block_groups: None, world_box: None, target: None, current_exposure: None, current_day: 1.0, current_middle: None, current_plain: None, current_night: None, night_target: 0.0, fire_pool: 0.0, fire_pool_now: 0.0, adapt_w: 0.0, eye_dim: 1.0, held_cover: None, last_tick: 0, fire_hist: FireHist::default(),
            exposure: Exposure::default(), fire_kept_from: FIRE_KEPT_FROM, grade: Grade::default(), light_curve: 0.6, sky_light_w_m2: None, stats: Stats::default(), living: fv_draw::Living::default(), time_offset_s: 0.0, figures, min_figure_px: 3.0, figure_look: FigureLook::default(), figure_radii: Default::default(), hold_poses: false, frame_key: None, frame_cache: None, uploaded: None,
            sky: Sky::afternoon(), far_blend: [0.0; 2], sky_pipe,
        }
    }

    /// A renderer with its own GPU device and an offscreen image, for
    /// recording and tests (native only). Prefers a real GPU, falls back to
    /// a software one (e.g. Mesa lavapipe).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_headless(width: u32, height: u32) -> Result<Renderer, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
            ..Default::default()
        })).map_err(|e| format!("no GPU adapter: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("fv-render"),
            required_limits: wgpu::Limits::downlevel_defaults(),
            ..Default::default()
        })).map_err(|e| format!("no GPU device: {e}"))?;
        let mut r = Renderer::new(device, queue, width, height, wgpu::TextureFormat::Rgba8Unorm);
        r.target = Some(r.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("output"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        }));
        Ok(r)
    }

    /// Which GPU this renderer runs on.
    pub fn device(&self) -> &wgpu::Device { &self.device }

    /// Draw figures in this look from the next frame (WO30): the current
    /// look or one of the pixel-art looks. The default is the current look.
    pub fn set_figure_look(&mut self, look: FigureLook) { self.figure_look = look }

    /// The look figures are drawn in.
    pub fn figure_look(&self) -> FigureLook { self.figure_look }

    /// Give the figure with this id its own bone radii (cells, one pair per
    /// bone of its plan, in `Plan::bones` order) in place of the plan's
    /// shares, until changed; `None` gives it the shares again. For bodies
    /// drawn with real measurements (WO30). Kept from frame to frame.
    pub fn set_figure_radii(&mut self, id: u64, radii: Option<Vec<(f32, f32)>>) {
        // Only usable radii are kept: from the first NaN, infinite, zero or
        // negative one on, the figure's bones fall back to their plan.
        let r = radii.map(|mut r| { r.truncate(r.iter().position(|&(a, b)| !(a.is_finite() && b.is_finite() && a > 0.0 && b > 0.0)).unwrap_or(r.len())); r });
        match r { Some(r) if !r.is_empty() => { self.figure_radii.insert(id, r); } _ => { self.figure_radii.remove(&id); } }
    }

    /// Forget every figure's own radii.
    pub fn clear_figure_radii(&mut self) { self.figure_radii.clear() }

    /// Living things (bodies, animals, moss and mould, the wind for
    /// foliage) to draw from the next frame on, until set again.
    pub fn set_living(&mut self, living: fv_draw::Living) {
        // Covers, foliage and whether there's wind go into the sprites
        // themselves (figures don't): a change makes them again.
        let l = &self.living;
        if l.covers != living.covers || l.foliage != living.foliage || l.twigs != living.twigs || l.snow != living.snow || (self.wind_speed() > 0.0) != (living.wind.xy != [0.0; 2]) { self.forget_frame() }
        self.living = living
    }

    /// Promise that the views drawn while `key` stays the same are the same
    /// view (the same cells, colours, bodies, blocks and haze), so the
    /// sprites made for the first can be drawn again without making or
    /// sending them: a sandbox redrawing one tick at 60 frames a second.
    /// Give a new key when the view changes, or when `grade`, `exposure`,
    /// `light_curve` or `sky_light_w_m2` are changed. None (the default)
    /// makes the sprites every frame.
    pub fn set_frame_key(&mut self, key: Option<u64>) { self.frame_key = key }

    /// Make the sprites again on the next frame, whatever the key.
    pub fn forget_frame(&mut self) { self.frame_cache = None; self.uploaded = None }

    /// Keep coarse blocks by group (a valley's bricks) instead of as one
    /// versioned list: `blocks` replaces the group's (empty removes it).
    /// Only the groups set since the last frame are made into sprites and
    /// only their chunks go to the GPU again. While any groups are kept,
    /// they are drawn instead of `View::blocks`; [`Renderer::drop_block_groups`]
    /// goes back.
    pub fn set_block_group(&mut self, group: u32, blocks: Vec<Block>) { self.set_block_group_far(group, blocks, Vec::new()) }

    /// [`Renderer::set_block_group`] for far land lit by shares: `far`,
    /// one for each block (or none: the blocks' own light), says how much of
    /// the sun, sky and moon reach it, and the light it's drawn with is
    /// those times the sky ([`Renderer::set_sky`]) each frame
    /// (`fv_draw::far_light`), so it follows the sky with nothing set again.
    pub fn set_block_group_far(&mut self, group: u32, blocks: Vec<Block>, far: Vec<fv_draw::far_light::Shares>) {
        assert!(far.is_empty() || far.len() == blocks.len(), "one share set for each block, or none");
        let was = self.kept_blocks();
        let g = self.block_groups.get_or_insert_with(BlockGroups::default);
        match block_extent(&blocks) { Some(e) => { g.extent.insert(group, e); } None => { g.extent.remove(&group); } }
        if blocks.is_empty() { g.cover.remove(&group); g.ground.remove(&group); } else { g.cover.insert(group, figures::Cover::new(blocks.iter())); g.ground.insert(group, figures::Ground::new(&blocks, &far)); }
        g.staged.insert(group, (blocks, far));
        // Whether the view is part of a larger world goes into its sprites.
        if self.kept_blocks() != was { self.forget_frame() }
    }

    /// Whether kept groups hold any blocks (as set, drawn from the next
    /// frame): the view is then part of a larger world, as with
    /// `View::blocks`.
    fn kept_blocks(&self) -> bool { self.block_groups.as_ref().is_some_and(|g| !g.extent.is_empty()) }

    /// Forget every kept group (the next frame draws none until set again).
    pub fn clear_block_groups(&mut self) { if self.kept_blocks() { self.forget_frame() } self.block_groups = Some(BlockGroups::default()) }

    /// The world's far x and y edges in the drawn view's cells (after any
    /// turn), for a view drawn from parts (dense cells and blocks): the
    /// faces on those planes, facing out, are cuts through the ground and
    /// are drawn as a section (their own colours in a dim daylight) where
    /// the sim's light leaves them darker. A whole box needs none (its
    /// edges are known). Kept until set again; view only.
    pub fn set_world_box(&mut self, far: Option<[i32; 2]>) { self.world_box = far }

    /// Stop keeping groups: `View::blocks` is drawn again.
    pub fn drop_block_groups(&mut self) { if self.kept_blocks() { self.forget_frame() } self.block_groups = None }

    /// The living things being drawn.
    pub fn living(&self) -> &fv_draw::Living { &self.living }

    /// The sim's sky this frame (read only): the sun's height sets the
    /// picture's colours (a warm low sun and cool shade at dawn and dusk,
    /// the night's blue, the sky behind the world, the haze). Brightness is
    /// still the sim's light through the exposure. Never set: a clear
    /// afternoon ([`Sky::afternoon`]).
    pub fn set_sky(&mut self, sky: &Sky) { self.sky = *sky }

    /// How far land's sun shares are drawn, as the valley's view sends it
    /// (`fv_draw::far_light::FarLight::blend`: the whole field moving from
    /// one sweep of its shadows to the next together). Kept until set
    /// again; never set, each share's latest trace.
    pub fn set_far_blend(&mut self, blend: [f32; 2]) { self.far_blend = blend }

    /// The light far land is drawn with: the sky's, and the blend.
    fn far(&self) -> fv_draw::far_light::FarLight { fv_draw::far_light::FarLight { blend: self.far_blend, ..far_light(&self.sky) } }

    /// The sky the colours follow (see [`Renderer::set_sky`]).
    pub fn sky(&self) -> &Sky { &self.sky }

    /// The wind's speed near the ground, m/s (0 = foliage stands still).
    fn wind_speed(&self) -> f32 { let w = self.living.wind.xy; (w[0] * w[0] + w[1] * w[1]).sqrt() }

    /// Render a view and read the image back: RGBA8, `width`×`height`, rows
    /// top to bottom. Needs a renderer from [`Renderer::new_headless`].
    #[cfg(not(target_arch = "wasm32"))]
    pub fn render(&mut self, view: &View, camera: &Camera) -> Vec<u8> {
        let target = self.target.clone().expect("render() needs a headless renderer");
        let out = target.create_view(&Default::default());
        self.draw(view, camera, &out);
        self.read_back(&target)
    }

    /// The final pass's tone curve alone (for tests): each of `hdr`
    /// (linear light, 1 = the exposure) as it shows under `sky`'s night,
    /// RGBA8, through the same composite pass as a frame, with no flames
    /// and no bloom. At most this renderer's width of them.
    #[doc(hidden)]
    #[cfg(not(target_arch = "wasm32"))]
    pub fn tone_probe(&mut self, hdr: &[[f32; 3]], sky: &Sky) -> Vec<[u8; 4]> {
        assert!(hdr.len() <= self.width as usize, "at most {} samples", self.width);
        let target = self.target.clone().expect("tone_probe() needs a headless renderer");
        let size = wgpu::Extent3d { width: self.width, height: self.height, depth_or_array_layers: 1 };
        let texture = |label| self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label), size, mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: NATIVE_FORMAT, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let (colour, flames, bloom) = (texture("probe colour"), texture("probe flames"), texture("probe bloom"));
        // f16 by truncation (monotonic), every row the same, alpha 1.
        let half = |v: f32| -> u16 {
            let b = v.max(0.0).to_bits();
            let e = ((b >> 23) & 0xff) as i32 - 127 + 15;
            if e <= 0 { 0 } else if e >= 31 { 0x7bff } else { ((e as u32) << 10 | (b >> 13) & 0x3ff) as u16 }
        };
        let mut row: Vec<u16> = Vec::with_capacity(4 * self.width as usize);
        for i in 0..self.width as usize { let c = hdr.get(i).copied().unwrap_or([0.0; 3]); row.extend([half(c[0]), half(c[1]), half(c[2]), half(1.0)]) }
        let data: Vec<u16> = (0..self.height).flat_map(|_| row.iter().copied()).collect();
        let zeros = vec![0u16; data.len()];
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(8 * self.width), rows_per_image: Some(self.height) };
        for (t, d) in [(&colour, &data), (&flames, &zeros), (&bloom, &zeros)] {
            self.queue.write_texture(wgpu::TexelCopyTextureInfo { texture: t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All }, bytemuck::cast_slice(d), layout, size);
        }
        let look = look::look(sky, [0; 3], None, 1.0, self.light_curve, None, 1.0);
        let globals = Globals {
            origin: [0; 2], native_size: [self.width, self.height], out_size: [self.width, self.height], scale: 1, tick: 0,
            inv_exposure: 1.0, day: 1.0 - look::nightness(sky), depth_div: 1.0, encode_srgb: !self.out_format.has_srgb_suffix() as u32,
            outline: [0.0; 4], light_curve: self.light_curve, depth_off: 0.0, section: [0; 2], wind: [0.0; 4], look, far: fv_draw::far_light::FarLight { blend: self.far_blend, ..far_light(sky) }.gpu(),
        };
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        let views = [&colour, &flames, &bloom].map(|t| t.create_view(&Default::default()));
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tone probe"),
            layout: &self.composite_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&views[0]) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&views[1]) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&views[2]) },
            ],
        });
        let out = target.create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tone probe"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &out, depth_slice: None, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
            });
            pass.set_pipeline(&self.composite_pipe);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([enc.finish()]);
        let px = self.read_back(&target);
        (0..hdr.len()).map(|i| [px[4 * i], px[4 * i + 1], px[4 * i + 2], px[4 * i + 3]]).collect()
    }

    /// The headless target's pixels: RGBA8, rows top to bottom.
    #[cfg(not(target_arch = "wasm32"))]
    fn read_back(&self, target: &wgpu::Texture) -> Vec<u8> {
        // Copy out, with rows padded to the GPU's 256-byte alignment.
        let row = self.width * 4;
        let padded = row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (padded * self.height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: target, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(self.height) } },
            wgpu::Extent3d { width: self.width, height: self.height, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map readback buffer"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("GPU poll");
        let data = slice.get_mapped_range().expect("read mapped buffer");
        let mut pixels = Vec::with_capacity((row * self.height) as usize);
        for y in 0..self.height as usize {
            let start = y * padded as usize;
            pixels.extend_from_slice(&data[start..start + row as usize]);
        }
        drop(data);
        buffer.unmap();
        pixels
    }

    /// Draw a view into `target` (an image of this renderer's size and
    /// format, e.g. a canvas's current texture). Works on the web too.
    pub fn draw(&mut self, view: &View, camera: &Camera, target: &wgpu::TextureView) {
        let scale = camera.scale.max(1);
        // The sprites: the last frame's again when the caller's key says the
        // view is the same, else made afresh.
        let key = self.frame_key;
        #[cfg(not(target_arch = "wasm32"))]
        let clock = std::time::Instant::now();
        let (frame, kept_sprites) = match (key, self.frame_cache.take()) {
            (Some(k), Some((was, f))) if k == was => (f, true),
            _ => {
                self.uploaded = None;
                let mut hist = std::mem::take(&mut self.fire_hist);
                let f = self.build(view, &mut hist);
                self.fire_hist = hist;
                (f, false)
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        let sprite_cpu_us = clock.elapsed().as_secs_f32() * 1e6;
        #[cfg(target_arch = "wasm32")]
        let sprite_cpu_us = 0.0;
        // Versioned coarse blocks: made into sprites and uploaded only when
        // their version changes.
        if view.blocks_version != 0 {
            // (Plant looks change with the seasons, not with the blocks'
            // version: a change in them remakes the blocks too.)
            let foliage = foliage_print(&self.living.foliage) ^ snow_print(&self.living.snow);
            if self.block_cache.as_ref().is_none_or(|c| c.version != view.blocks_version || c.foliage != foliage) {
                let colours: Vec<[f32; 3]> = view.colours.iter().map(|&c| srgb_to_linear(self.grade.apply(c))).collect();
                let leafy = leafy_map(&self.living.foliage);
                let looks = PlantLooks { foliage: &self.living.foliage, leafy: &leafy, grade: &self.grade, snow: &self.living.snow, columns: view.nx * view.ny };
                let b = block_sprites(&view.blocks, None, &colours, srgb_to_linear(CHAR), srgb_to_linear(ASH), frame.sky, &looks);
                let all: Vec<Sprite> = b.solid.iter().chain(&b.tufts).copied().collect();
                let bytes: &[u8] = bytemuck::cast_slice(&all);
                let buf = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("blocks"), size: (bytes.len() as u64).max(64), usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
                if !bytes.is_empty() { self.queue.write_buffer(&buf, 0, bytes) }
                // Their light, sorted once, for this frame's exposure and
                // every frame's until they change.
                let (mut lit, mut top) = (b.lit, b.top);
                lit.sort_unstable_by(|a, b| a.total_cmp(b));
                top.sort_unstable_by(|a, b| a.total_cmp(b));
                self.block_cache = Some(BlockCache { version: view.blocks_version, foliage, buf, solid: b.solid.len() as u32, tufts: b.tufts.len() as u32, lit, top });
            }
        }
        // Kept groups: sprite the groups set since the last frame, and send
        // only their chunks again. When the plant looks change, every group
        // holding grass or leaves is made again too.
        if let Some(g) = self.block_groups.as_mut() {
            let foliage = foliage_print(&self.living.foliage) ^ snow_print(&self.living.snow);
            if foliage != g.foliage {
                g.restage_plants();
                g.foliage = foliage;
            }
            if !g.staged.is_empty() {
                let colours: Vec<[f32; 3]> = view.colours.iter().map(|&c| srgb_to_linear(self.grade.apply(c))).collect();
                let leafy = leafy_map(&self.living.foliage);
                let looks = PlantLooks { foliage: &self.living.foliage, leafy: &leafy, grade: &self.grade, snow: &self.living.snow, columns: view.nx * view.ny };
                g.apply(&self.device, &self.queue, &colours, srgb_to_linear(CHAR), srgb_to_linear(ASH), frame.sky, &looks);
            }
        }
        let groups = self.block_groups.is_some();
        let chunks: Vec<(wgpu::Buffer, u32, u32)> = match self.block_groups.as_ref() {
            Some(g) => g.chunks.values().filter(|c| c.solid + c.tufts > 0).map(|c| (c.buf.clone(), c.solid, c.tufts)).collect(),
            None => if view.blocks_version != 0 { self.block_cache.iter().map(|c| (c.buf.clone(), c.solid, c.tufts)).collect() } else { Vec::new() },
        };
        // How much of the picture the fire's pool fills: a top cell shows as
        // a diamond of 4 sprite pixels (world (x, y) at 2(x − y), x + y),
        // each `scale` screen pixels a side.
        // Only the pool's tops on screen count (the sprite's place, as
        // below), and their light is what the eye keys on.
        let on_screen = |list: &[(f32, [i32; 3])]| -> Vec<f32> {
            let n = [self.width.div_ceil(scale) as i32, self.height.div_ceil(scale) as i32];
            let [cx, cy, cz] = camera.centre;
            let o = [n[0] / 2 - 2 * (cx - cy) - 2, n[1] / 2 - (cx + cy - 2 * cz) - 2];
            list.iter().filter(|(_, c)| { let (sx, sy) = (2 * (c[0] - c[1]) + o[0], c[0] + c[1] - 2 * c[2] + o[1]); sx > -4 && sy > -4 && sx < n[0] && sy < n[1] }).map(|(l, _)| *l).collect()
        };
        let pool_seen = on_screen(&frame.fire_light);
        // (And what the eye adapts its middle to: what it sees, not all
        // the world loaded round it.)
        let seen = on_screen(&frame.seen_light);
        // (Each column once: grass counts its tufts and the soil under them.)
        let columns = { let mut c: Vec<[i32; 2]> = frame.fire_light.iter().map(|(_, c)| [c[0], c[1]]).collect(); c.sort_unstable(); c.dedup(); c };
        let columns_seen = {
            let n = [self.width.div_ceil(scale) as i32, self.height.div_ceil(scale) as i32];
            let [cx, cy, cz] = camera.centre;
            let o = [n[0] / 2 - 2 * (cx - cy) - 2, n[1] / 2 - (cx + cy - 2 * cz) - 2];
            let z_of: std::collections::HashMap<[i32; 2], i32> = frame.fire_light.iter().map(|(_, c)| ([c[0], c[1]], c[2])).collect();
            columns.iter().filter(|c| { let z = z_of[*c]; let (sx, sy) = (2 * (c[0] - c[1]) + o[0], c[0] + c[1] - 2 * z + o[1]); sx > -4 && sy > -4 && sx < n[0] && sy < n[1] }).count()
        };
        let pool_share = columns_seen as f32 * 4.0 * (scale * scale) as f32 / (self.width * self.height).max(1) as f32;
        let (exposure, day, middle, plain, night_ratio) = self.choose_exposure(&frame, view.tick, groups || view.blocks_version != 0, &pool_seen, pool_share, &seen);
        if let Some(c) = look::cloudiness(&self.sky, look::sun_elevation(&self.sky)) { self.held_cover = Some(c) }
        let mut look = look::look_held(&self.sky, camera.centre, frame.floor_z, exposure, self.light_curve, middle, plain, self.eye_dim, self.held_cover);
        look.set_night_ratio(night_ratio);
        let dim_curve = look.dim_curve();
        let kept = chunks.iter().fold((0, 0), |a, c| (a.0 + c.1 as usize, a.1 + c.2 as usize));
        // (Lifted: by a flatter curve, or by adapting below the usual floor.)
        let adapted = self.exposure.adapt && (dim_curve < self.light_curve - 1e-3 || exposure < self.exposure.min_w_m2 * 0.99 || self.eye_dim < 0.99);
        self.stats = Stats { blocks: frame.blocks.len() + kept.0, tufts: frame.tufts.len() + kept.1, smoke: frame.smoke.len(), flames: frame.flames.len(), twigs: frame.twigs.len(), exposure, kept_sprites, sprite_cpu_us, adapted, dim_curve, fire_eye: self.adapt_w, fire_pool: self.fire_pool, fire_pool_now: self.fire_pool_now, night_fill: frame.night_fill, low_sky: look.low_sky(), night_eye: night_ratio, night_exposure: self.night_target, ..Stats::default() };

        let native_size = [self.width.div_ceil(scale), self.height.div_ceil(scale)];
        self.ensure_native(native_size);
        // Put the centre cell's sprite in the middle of the image.
        let [cx, cy, cz] = camera.centre;
        let origin = [native_size[0] as i32 / 2 - 2 * (cx - cy) - 2, native_size[1] as i32 / 2 - (cx + cy - 2 * cz) - 2];
        let encode_srgb = !self.out_format.has_srgb_suffix();
        // The depth key (x + y + z of a sprite's nearest cell) spans the
        // dense cells and any blocks: a whole box gives 0 … nx + ny + nz.
        let (depth_off, depth_div) = {
            let a = view.at;
            let (mut lo, mut hi) = (a[0] + a[1] + a[2], a[0] + a[1] + a[2] + (view.nx + view.ny + view.nz) as i32);
            for b in &view.blocks { let k = b.at[0] + b.at[1] + b.at[2]; lo = lo.min(k); hi = hi.max(k + 3 * b.size as i32) }
            // Kept groups count as blocks do.
            for &(l, h) in self.block_groups.iter().flat_map(|g| g.extent.values()) { lo = lo.min(l); hi = hi.max(h) }
            (lo as f32, (hi - lo + 4) as f32)
        };
        let globals = Globals {
            origin,
            native_size,
            out_size: [self.width, self.height],
            scale,
            tick: view.tick as u32,
            inv_exposure: 1.0 / exposure,
            day,
            depth_div,
            encode_srgb: encode_srgb as u32,
            // The outline: a darker shade of the sky behind it, so it never
            // shows as a pale line against a night sky.
            outline: { let t = look.sky_top(); [t[0] * 0.25, t[1] * 0.25, t[2] * 0.25, 1.0] },
            look,
            light_curve: self.light_curve,
            depth_off,
            section: self.world_box.map_or([0; 2], |b| [b[0].max(0), b[1].max(0)]),
            wind: {
                let w = self.living.wind;
                let t = (view.tick % 72_000) as f32 * TICK_SECONDS + self.time_offset_s;
                if self.wind_speed() > 0.0 { [w.xy[0], w.xy[1], w.gust.clamp(0.0, 1.0), t] } else { [0.0; 4] }
            },
            far: self.far().gpu(),
        };
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));

        // All sprites in one buffer: twigs, blocks, tufts, smoke, flames
        // (sent again only when they were made again).
        let [twig_range, ranges @ ..] = {
            let mut start = 0u32;
            [&frame.twigs, &frame.blocks, &frame.tufts, &frame.smoke, &frame.flames].map(|v| { let r = start..start + v.len() as u32; start = r.end; r })
        };
        if key.is_none() || self.uploaded != key || self.instances.is_none() {
            let all: Vec<Sprite> = [&frame.twigs, &frame.blocks, &frame.tufts, &frame.smoke, &frame.flames].into_iter().flatten().copied().collect();
            let bytes: &[u8] = bytemuck::cast_slice(&all);
            let need = (bytes.len() as u64).max(64);
            if self.instances.as_ref().is_none_or(|(_, cap)| *cap < need) {
                let cap = need.next_power_of_two();
                let buf = self.device.create_buffer(&wgpu::BufferDescriptor { label: Some("sprites"), size: cap, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
                self.instances = Some((buf, cap));
            }
            let (buf, _) = self.instances.as_ref().unwrap();
            if !bytes.is_empty() { self.queue.write_buffer(buf, 0, bytes) }
            self.uploaded = key;
        }
        let (buf, _) = self.instances.as_ref().unwrap();

        #[cfg(not(target_arch = "wasm32"))]
        let clock = std::time::Instant::now();
        // What's drawn as coarse blocks shades the figures from a low sun's
        // sky and from the night fill (looked at only when there is one).
        let dusk = if self.living.figures.is_empty() { 0.0 } else { figures::dusk_glow(look::sun_elevation(&self.sky)) };
        // Only the blocks over the view's own columns (and the ring round
        // them) can shade a figure in it: gathered once a frame.
        let (lo, hi) = ([view.at[0] - 1, view.at[1] - 1], [view.at[0] + view.nx as i32 + 1, view.at[1] + view.ny as i32 + 1]);
        let near = (!self.living.figures.is_empty() && (dusk > 0.0 || frame.fill != [0.0; 3])).then(|| if self.kept_blocks() {
            figures::Cover::within(self.block_groups.as_ref().map(|g| g.cover.values()).into_iter().flatten(), lo, hi)
        } else {
            figures::Cover::within(std::iter::once(&figures::Cover::new(view.blocks.iter())), lo, hi)
        });
        let cover: Vec<&figures::Cover> = near.iter().collect();
        let drawn = {
            let clock = (view.tick % 72_000) as f32 * TICK_SECONDS + self.time_offset_s;
            held::frame(view, &self.living.figures, self.figure_look, self.min_figure_px, clock, self.hold_poses)
        };
        // Where no dense cell lies under a figure (a world drawn as blocks,
        // as the game's is), the light of the kept block it stands on.
        let far_now = self.far();
        let grounds = self.block_groups.as_ref().map(|g| &g.ground);
        let under = |p: [f32; 3]| grounds.and_then(|g| figures::Ground::under(g.values(), p, &far_now));
        let (bones, shadows) = figures::bones(view, &drawn, &self.grade, &frame.surface_light, &frame.surface_sky, frame.mean_light, frame.fill, &frame.fires, dusk, &cover, self.min_figure_px, self.figure_look, &self.figure_radii, &under);
        self.stats.figures = self.living.figures.len();
        self.stats.bones = bones.len();
        #[cfg(not(target_arch = "wasm32"))]
        { self.stats.figure_cpu_us = clock.elapsed().as_secs_f32() * 1e6; }
        let native = self.native.as_ref().unwrap();
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sprites"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: &native.colour,
                        depth_slice: None,
                        resolve_target: None,
                        // Alpha 0 marks "nothing drawn here" for the outline
                        // (the sky, drawn first, keeps it).
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                    }),
                    // No surface: as far as the depth goes (the figures show).
                    // Kept only for figures to read.
                    Some(wgpu::RenderPassColorAttachment { view: &native.surface, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: if bones.is_empty() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store } } }),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &native.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.sprite_group, &[]);
            pass.set_pipeline(&self.sky_pipe);
            pass.draw(0..3, 0..1);
            for (k, (pipe, range)) in [&self.block_pipe, &self.tuft_pipe, &self.smoke_pipe].into_iter().zip(ranges.clone()).enumerate() {
                // Living figures between the tufts and the smoke, in their own
                // passes (none: nothing changes); the smoke in a pass of its
                // own, without the surface target (if there is any).
                if k == 2 && bones.is_empty() && range.is_empty() && twig_range.is_empty() { break }
                if k == 2 {
                    drop(pass);
                    self.figures.encode(&self.device, &self.queue, &mut enc, native_size, &native.colour, &native.depth, &native.surface, &bones, shadows);
                    pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("smoke"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &native.colour, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store } })],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &native.depth, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }), stencil_ops: None }),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    pass.set_bind_group(0, &self.sprite_group, &[]);
                    // Twigs after the blocks, tufts and figures, blended
                    // over them (a cell's own leaves, nearer by half a
                    // cell, cover its twig; a figure in front of it too).
                    if !twig_range.is_empty() {
                        pass.set_vertex_buffer(0, buf.slice(..));
                        pass.set_pipeline(&self.twig_pipe);
                        pass.draw(0..6, twig_range.clone());
                    }
                }
                if !range.is_empty() {
                    pass.set_vertex_buffer(0, buf.slice(..));
                    pass.set_pipeline(pipe);
                    pass.draw(0..6, range);
                }
                // The kept coarse blocks, after this frame's own blocks and
                // tufts, with the same pipelines.
                if k < 2 {
                    for (cb, solid, tufts) in &chunks {
                        let r = if k == 0 { 0..*solid } else { *solid..*solid + *tufts };
                        if !r.is_empty() {
                            pass.set_vertex_buffer(0, cb.slice(..));
                            pass.set_pipeline(pipe);
                            pass.draw(0..6, r);
                        }
                    }
                }
            }
        }
        {
            // Flames on their own: their light adds up linearly behind the
            // nearest solid (depth tested, not written).
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("flames"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &native.flames,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &native.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let range = ranges[3].clone();
            if !range.is_empty() {
                pass.set_bind_group(0, &self.sprite_group, &[]);
                pass.set_vertex_buffer(0, buf.slice(..));
                pass.set_pipeline(&self.flame_pipe);
                pass.draw(0..6, range);
            }
        }
        // Bloom, at native size: blur what's far over the exposure across,
        // then down, so the final pass reads it once per native pixel.
        for (label, view, pipe, group) in [
            ("bloom across", &native.bloom_across, &self.bloom_across_pipe, &native.across_group),
            ("bloom down", &native.bloom, &self.bloom_down_pipe, &native.down_group),
        ] {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.composite_pipe);
            pass.set_bind_group(0, &native.group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([enc.finish()]);
        // Kept for the next frame under the same key.
        self.frame_cache = key.map(|k| (k, frame));
    }

    /// (Re)make the native image when its size changes.
    fn ensure_native(&mut self, size: [u32; 2]) {
        if self.native.as_ref().is_some_and(|n| n.size == size) { return }
        let texture = |format, usage| self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        }).create_view(&Default::default());
        let colour = texture(NATIVE_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let flames = texture(NATIVE_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let depth = texture(DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let surface = texture(SURFACE_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        self.figures.forget_targets();
        let bloom_across = texture(NATIVE_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let bloom = texture(NATIVE_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        // Binding 3 is never the image the pass draws into.
        let group_reading = |label, input: &wgpu::TextureView| self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.composite_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&colour) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&flames) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(input) },
            ],
        });
        let across_group = group_reading("bloom across", &bloom);
        let down_group = group_reading("bloom down", &bloom_across);
        let group = group_reading("composite", &bloom);
        self.native = Some(Native { size, colour, flames, depth, surface, bloom_across, bloom, across_group, down_group, group });
    }

    /// Pick this frame's exposure and how much like day the scene is.
    ///
    /// Day or night: by day nearly every top face gets skylight, so the
    /// middle top face is lit about as well as the well-lit ones; at night
    /// only those near a fire are lit and the middle one is dark. So
    /// day-ness = (median top light) ÷ (well-lit light), eased into 0…1.
    /// (A big fire in a small box can fool that; when the caller knows the
    /// sky, `Exposure::sky_w_m2` settles it.)
    ///
    /// Exposure: a high percentile of the lit surfaces, never below the gain
    /// cap, held higher at night (`night_hold`), then eased toward over about
    /// a second of simulated time and limited in speed, like an eye.
    ///
    /// With night adaptation ([`Exposure::adapt`]), also the light on the
    /// scene's middle surface, eased like the exposure: how it shows is the
    /// light pass's (look.rs).
    fn choose_exposure(&mut self, frame: &Frame, tick: u64, kept: bool, pool: &[f32], pool_share: f32, seen: &[f32]) -> (f32, f32, Option<(f32, f32)>, Option<f32>, f32) {
        let e = self.exposure;
        // With kept blocks, their (sorted) light counts too: the same
        // percentiles as over all of it, without walking it each frame.
        let (lit, top): (&[f32], &[f32]) = match (self.block_groups.as_ref(), self.block_cache.as_ref().filter(|_| kept)) {
            (Some(g), _) => (&g.lit, &g.top),
            (None, Some(c)) => (&c.lit, &c.top),
            (None, None) => (&[], &[]),
        };
        // Far blocks lit by shares: a fixed sample of them, lit by the sky
        // now, each counting for the blocks it stands for (far_sample.rs).
        let far = self.block_groups.as_ref().filter(|g| !g.far.is_empty()).map(|g| g.far.lights(&self.far(), LIT_MIN));
        let pick = |samples: &[f32], sorted: &[f32], sample: Option<&Vec<f32>>, q: f32| match (sample, &far) {
            (Some(s), Some(f)) => far_sample::percentile_mixed(samples, sorted, s, f.weight, q),
            _ => percentile_with(samples, sorted, q),
        };
        let key = pick(&frame.lit_light, lit, far.as_ref().map(|f| &f.lit), e.percentile);
        // An eye by a fire adapts to its pool, as much as the pool fills
        // what it sees: wholly once it fills `POOL_KEYS` of the picture,
        // less as it shrinks to a spark in a moonlit valley (a wide valley
        // would otherwise hold the exposure at the moon's and every firelit
        // spot at full; a far fire mustn't darken it all). Eased in log
        // steps, so it changes smoothly as the camera moves and the fire
        // grows. (Its light comes as sparse packets, most cells few: the
        // same upper quartile as the whole view's key.)
        let plain_key = key;
        // (Eased as the exposure is: a fire catching fills its pool at
        // once.)
        let dt = tick.saturating_sub(self.last_tick).max(1) as f32 * TICK_SECONDS;
        let k = 1.0 - (-dt / e.adapt_seconds.max(1e-3)).exp();
        let pool_now = smooth01(pool_share / POOL_KEYS);
        self.fire_pool_now = pool_now;
        self.fire_pool += (pool_now - self.fire_pool) * k;
        if self.fire_pool < 1e-3 { self.fire_pool = 0.0 }
        let pool_w = self.fire_pool;
        let key = if pool.is_empty() || key <= 0.0 { key } else {
            let pool_key = percentile_with(pool, &[], e.percentile);
            if pool_key > key { key * (pool_key / key).powf(pool_w) } else { key }
        };
        let middle = pick(&frame.top_light, top, far.as_ref().map(|f| &f.top), 0.5);
        let guess = if key > 0.0 { ((middle / key - 0.05) / 0.25).clamp(0.0, 1.0) } else { 0.0 };
        // A sky of 200 W/m² or more is full day.
        let day_now = e.sky_w_m2.map_or(guess, |sky| (sky / 200.0).clamp(0.0, 1.0));
        let hold = e.night_hold + (1.0 - e.night_hold) * day_now;
        // (An eye adapting to the night goes on down to the dimmest light
        // that counts as lit: the sim's moonlit ground is about that.)
        let pa = partial_adaptation(key);
        // (How much dimmer the eye shows its key: by the fixed exposure when
        // one is set, which stands for the key; held while nothing in view
        // is lit, as an empty view says nothing of the light.)
        match e.fixed {
            Some(f) => self.eye_dim = partial_adaptation(f).powf(-self.light_curve),
            None if key > 0.0 => self.eye_dim = pa.powf(-self.light_curve),
            None => {}
        }
        let floor = if e.adapt { e.min_w_m2.min(ADAPT_MIN_W_M2) } else { e.min_w_m2 };
        let target = (key * hold * pa).max(floor);
        let plain_target = (plain_key * hold * partial_adaptation(plain_key)).max(floor);
        let dt = tick.saturating_sub(self.last_tick).max(1) as f32 * TICK_SECONDS;
        let k = 1.0 - (-dt / e.adapt_seconds.max(1e-3)).exp();
        // Ease in log space, and never faster than `max_rate`.
        let limit = e.max_rate.powf(dt);
        let ease = |last: f32, target: f32| last * (target / last).powf(k).clamp(1.0 / limit, limit);
        let (exposure, day) = match self.current_exposure {
            None => (target, day_now),
            Some(last) => (ease(last, target), self.current_day + (day_now - self.current_day) * k),
        };
        self.current_exposure = Some(exposure);
        self.current_day = day;
        self.last_tick = tick;
        let exposure = e.fixed.unwrap_or(exposure);
        // The eye's adjustments to a fire come on as one comes into view and
        // go as it leaves, eased like the exposure (not flipping in a frame);
        // its middle held while they go.
        let fire = e.adapt && !frame.fires.is_empty();
        self.adapt_w += (if fire { 1.0 } else { 0.0 } - self.adapt_w) * k;
        if !fire && self.adapt_w < 0.005 { self.adapt_w = 0.0 }
        if fire {
            // (The dense cells' own light; kept blocks', lit only, when
            // there are none.)
            let seen_middle = (!seen.is_empty()).then(|| percentile(seen, ADAPT_PERCENTILE));
            let middle_now = seen_middle.unwrap_or_else(|| pick(&[], lit, far.as_ref().map(|f| &f.lit), ADAPT_PERCENTILE)).max(ADAPT_MIN_W_M2 * 1e-3);
            self.current_middle = Some(self.current_middle.map_or(middle_now, |last| ease(last, middle_now)));
        }
        if self.adapt_w == 0.0 { self.current_middle = None }
        // (Eased from the exposure as the fire came into view.)
        self.current_plain = match (self.current_middle, self.current_plain) {
            (None, _) => None,
            (Some(_), None) => Some(exposure.min(plain_target)),
            (Some(_), Some(last)) => Some(ease(last, plain_target)),
        };
        if e.fixed.is_some() { self.current_plain = None }
        let plain = self.current_plain;
        // By a fire, the eye looking away from it sees the night as it
        // would without the fire: the exposure the night sky's light alone
        // would give, every dense surface loaded metered on its light times
        // its sky share (above: the view's, or the pool's own; whatever the fire lights or
        // the screen shows: steady as the fire flickers and the view
        // moves), with the kept blocks and far land, by the same rule as the
        // exposure; with no shares given, no night of its own to see; the
        // sky's share of each light is
        // drawn at that (light.wgsl `sky_share`), never darker than the
        // fire's exposure draws it.
        // (Held as the eye eases off a fire gone from view.)
        self.night_target = 0.0;
        self.current_night = if e.fixed.is_some() || self.adapt_w == 0.0 { None } else if !fire { self.current_night } else {
            let key = if frame.night_lit.is_empty() { 0.0 } else { pick(&frame.night_lit, lit, far.as_ref().map(|f| &f.lit), e.percentile) };
            if key <= 0.0 { None } else {
            let target = (key * hold * partial_adaptation(key)).max(floor);
            self.night_target = target;
            Some(self.current_night.map_or(exposure.min(target), |last| ease(last, target))) }
        };
        // (Not drawn yet: `NIGHT_EYE`.)
        let night_ratio = if !NIGHT_EYE { 1.0 } else { self.current_night.map_or(1.0, |n| (exposure / n).max(1.0) * self.adapt_w + (1.0 - self.adapt_w)) };
        (exposure, day, self.current_middle.map(|m| (m, self.adapt_w)), plain, night_ratio)
    }

    /// Walk the view and make this frame's sprites.
    fn build(&self, view: &View, hist: &mut FireHist) -> Frame {
        let adapt = self.exposure.adapt;
        let (nx, ny, nz) = (view.nx, view.ny, view.nz);
        let idx = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
        // Does this neighbour block the view? Outside the box never does.
        let solid = |x: usize, y: usize, z: usize| x < nx && y < ny && z < nz && view.cells[idx(x, y, z)].kind == SOLID;
        // A partly gone solid drawn smaller (see `shrinks`), and whether a
        // neighbour hides the face against it: one drawn smaller doesn't.
        let shrunk = |x: usize, y: usize, z: usize| shrinks(&view.cells[idx(x, y, z)], (z + 1 < nz).then(|| view.cells[idx(x, y, z + 1)].kind));
        let hides = |x: usize, y: usize, z: usize| solid(x, y, z) && !shrunk(x, y, z);
        let colours: Vec<[f32; 3]> = view.colours.iter().map(|&c| srgb_to_linear(self.grade.apply(c))).collect();
        let (char_lin, ash_lin) = (srgb_to_linear(CHAR), srgb_to_linear(ASH));

        // First, which cells are seen: surfaces (with an open side toward the
        // camera) and gas thick or hot enough to show.
        let mut surfaces: Vec<(usize, [bool; 3])> = Vec::new();
        let mut gases: Vec<usize> = Vec::new();
        for z in 0..nz { for y in 0..ny { for x in 0..nx {
            let i = idx(x, y, z);
            let c = &view.cells[i];
            if c.kind != AIR {
                // (A smaller cell still sits on all of its floor.)
                let open = [!hides(x + 1, y, z), !hides(x, y + 1, z), !solid(x, y, z + 1)];
                if open != [false; 3] { surfaces.push((i, open)) }
            }
            if c.kind != SOLID && (gas_tau(c) > SMOKE_MIN_TAU || c.glow.iter().sum::<f32>() > FLAME_MIN_W) { gases.push(i) }
        }}}

        // The light field comes from a few random light packets per cell each
        // tick, so on its own it speckles. Average each seen cell's light with
        // its seen neighbours (3×3×3, a few times over), a view-only smoothing.
        let surface_cells: Vec<usize> = surfaces.iter().map(|s| s.0).collect();
        let raw: Vec<[f32; 3]> = surface_cells.iter().map(|&i| view.cells[i].light).collect();
        // A lone packet landing far from any other light (firelight on a
        // distant wall at night) would smooth into a coloured blob: clamp
        // each cell to a few times what its neighbours got.
        let floor = self.current_exposure.unwrap_or(self.exposure.min_w_m2) * SPECKLE_FLOOR;
        // Part of a larger world (drawn beside land lit cell by cell, not
        // smoothed): smooth only among cells of the same kind, so tufts
        // aren't darkened by the soil under them. A whole box as always.
        let part = !view.blocks.is_empty() || view.blocks_version != 0 || view.at != [0; 3] || self.kept_blocks();
        // Firelight is looked after by night only: by day the sun's light
        // and the fire's are drawn as the sim gives them.
        let mut fires = if look::nightness(&self.sky) > 0.5 { fire_field(view) } else { None };
        let sim_light = fires.is_some().then(|| raw.clone());
        let (raw, lone) = despeckle(view, &surface_cells, raw, floor, part);
        let (raw, spread) = keep_firelight(view, &surface_cells, raw, sim_light.as_deref(), lone, fires.as_ref(), floor, part);
        let mut surface_light = smooth_colour(view, &surface_cells, raw, part);
        let fire_lights = fires.as_mut().map(|f| std::mem::take(&mut f.lights)).unwrap_or_default();
        // The exposure and the scene's middle are metered on the light as
        // drawn, the fire's pools included (by a fire the sim's packets are
        // sparse: most firelit cells caught none this tick, and their light
        // is what the pool gives back); the night fill on the light without
        // the pools (what was moved put back), as it stands for the sky.
        // Which surfaces the fire lights more than the sky does
        // (`keep_firelight`; one it doesn't pool, such as ground under a
        // roof, counts as before, by its nearness to the fire).
        let mut fire_lit = vec![true; surface_cells.len()];
        if let Some(p) = spread.as_ref() { for (&k, &f) in p.at.iter().zip(&p.fire_lit) { fire_lit[k] = f } }
        // How much of each surface's light is the night sky's (drawn as an
        // eye adapted to the night sees it, `SKY_SHARE_STEPS`): what a
        // fire pools, its own share; elsewhere the view's where it gives
        // one, and where it doesn't, none under a roof within a fire's
        // reach and all otherwise.
        let mut sky_share = vec![1.0f32; surface_cells.len()];
        // (Whether the view gives any: a view without them, its cells lit
        // by whole packets, says too little of the night's own light for
        // the night's eye, which then has none of its own to see.)
        let shares_given = fires.is_some() && surface_cells.iter().any(|&i| view.cells[i].sky > 0.0);
        if let Some(ff) = fires.as_ref() {
            let r = roofs(view);
            for (k, &i) in surface_cells.iter().enumerate() { let col = i % (nx * ny); if ff.weight(col) > 0.0 && r[col] > i / (nx * ny) + 1 { sky_share[k] = 0.0 } if view.cells[i].sky > 0.0 { sky_share[k] = view.cells[i].sky } }
        }
        if let Some(p) = spread.as_ref() { for (&k, &q) in p.at.iter().zip(&p.sky) { sky_share[k] = q } }
        // (Which fire pools each surface, and how much of it it sees.)
        let mut near_fire: Vec<Option<(usize, f32)>> = vec![None; surface_cells.len()];
        if let Some(p) = spread.as_ref() { for (&k, &f) in p.at.iter().zip(&p.seen_by) { near_fire[k] = Some(f) } }
        let pools = spread.map(|p| { let moved = smooth(view, &p.cells, p.moved, SMOOTH_PASSES, part); (p.at, p.add, moved) });
        let metered = pools.as_ref().map(|(at, _, moved)| {
            let mut l = surface_light.clone();
            for (&k, m) in at.iter().zip(moved) { for b in 0..3 { l[k][b] += m[b] } }
            l
        });
        // An eye adapting to the night: the moon's or the dusk sky's light
        // reaches the sim's ground as a few packets here and there, most
        // cells none at all; every surface open to the sky is drawn with at
        // least a share of what that light averages (`night_fill`), in the
        // sky's colour, never more than a small share of the exposure. What
        // the sky can't reach (inside a hut) and a moonless night get none;
        // the exposure and the middle go by the sim's light alone.
        // Snow lying (WO28, view only): which columns' tops are open to the
        // sky (see `snow_here`).
        let snow_roofs = if self.living.snow.any() { roofs(view) } else { Vec::new() };
        let (fill, roofs) = if adapt && (self.sky.moon_uw_m2 > 0 || self.sky.sky_w_m2 > 0) {
            let roofs = roofs(view);
            let cap = self.exposure.fixed.or(self.current_exposure).unwrap_or(self.exposure.min_w_m2) * ADAPT_FILL_MAX;
            let fill = (ADAPT_FILL * look::nightness(&self.sky) * night_fill(view, &surface_cells, metered.as_ref().unwrap_or(&surface_light), &roofs)).min(cap);
            (SKY_BANDS.map(|b| b * fill), roofs)
        } else { ([0.0; 3], Vec::new()) };
        if let Some((at, add, _)) = pools {
            for (&k, add) in at.iter().zip(&add) { for b in 0..3 { surface_light[k][b] += add[b] } }
        }
        // (The fire's light on each surface, pooled as above, still goes
        // with the few packets of this tick: kept over ticks, `FireHist`.)
        // The exposure, the middle and the night's key still go by this
        // tick's light, as before: only what is drawn is kept over ticks.
        let tick_light = if shares_given { surface_light.clone() } else { Vec::new() };
        // (Kept only as the night comes on: through dusk the light is drawn
        // as it arrives, as before, and kept light eased in over
        // `fire_kept_from` to full night, so nothing jumps as the sun goes.)
        let kept_by = { let t = ((look::nightness(&self.sky) - self.fire_kept_from) / (1.0 - self.fire_kept_from).max(1e-6)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
        match fires.as_ref() { Some(ff) if shares_given && kept_by > 0.0 => hist.steady(view, ff, &surface_cells, &mut surface_light, &sky_share, &near_fire, kept_by), _ => hist.clear() }
        let surface_glow = glow_split(view, &surface_cells);
        let gas_glow = glow_split(view, &gases);
        // Gas records only the light it caught, and thin gas catches a packet
        // rarely (so most smoke cells caught nothing this tick, a few caught a
        // lot). The light passing through is about (light caught nearby) ÷
        // (share of light the gas nearby catches): smooth both, then divide.
        // Only the brightness is taken per cell: each packet is one colour, so
        // per-band gas light would show as red, green and blue blobs. The
        // colour is the scene's light colour (the average over all surfaces).
        let mean_light = {
            let n = surface_light.len().max(1) as f32;
            let s = surface_light.iter().fold([0.0f32; 3], |a, l| [a[0] + l[0], a[1] + l[1], a[2] + l[2]]);
            [s[0] / n, s[1] / n, s[2] / n]
        };
        let scene_tint = {
            let sum: f32 = mean_light.iter().sum();
            if sum > 0.0 { mean_light.map(|v| v / sum) } else { [1.0 / 3.0; 3] }
        };
        // (Smoke in grass or leaves: the view gives that cell the light
        // arriving at it, so its gas's catch is that light times its share.)
        let caught_at = |i: usize| { let c = &view.cells[i]; let l: f32 = c.light.iter().sum(); if c.kind == POROUS { l * (1.0 - (-gas_tau_sim(c)).exp()) } else { l } };
        let caught = smooth(view, &gases, gases.iter().map(|&i| [caught_at(i); 3]).collect(), GAS_SMOOTH_PASSES, false);
        let share = smooth(view, &gases, gases.iter().map(|&i| [1.0 - (-gas_tau_sim(&view.cells[i])).exp(); 3]).collect(), GAS_SMOOTH_PASSES, false);
        let gas_light: Vec<[f32; 3]> = caught.iter().zip(&share).map(|(c, s)| scene_tint.map(|t| t * c[0] / s[0].max(0.02))).collect();

        // The sky a water surface mirrors: the skylight the caller gave, split
        // into visible bands as fv-core's clear skylight is (red 15 %, green
        // 17 %, blue 23 % of it), going grey as cloud covers it (the same
        // light, a faint blue left: an overcast sky's), else the scene's
        // average light as a stand-in. (The cover as the look reads it: by
        // the beam by day, the last such read at dusk.)
        let cover = look::cloudiness(&self.sky, look::sun_elevation(&self.sky)).or(self.held_cover).unwrap_or(0.0);
        let bands = [0, 1, 2].map(|k| { let clear = [0.15, 0.17, 0.23][k]; clear + ([0.175, 0.183, 0.192][k] - clear) * cover });
        let sky = match self.sky_light_w_m2 { Some(w) => bands.map(|b| b * w), None => mean_light };
        let mut f = Frame { sky, mean_light, night_fill: fill.iter().sum(), fill, fires: fire_lights, ..Frame::default() };
        f.surface_light = surface_cells.iter().copied().zip(surface_light.iter().copied()).collect();
        f.surface_light.sort_unstable_by_key(|p| p.0);
        // (And of it, the night sky's share: for figures, `figures::bones`.)
        f.surface_sky = surface_cells.iter().copied().zip((0..surface_cells.len()).map(|k| tick_light.get(k).unwrap_or(&surface_light[k])).zip(&sky_share).map(|(l, q)| l.map(|v| v * q))).collect();
        f.surface_sky.sort_unstable_by_key(|p| p.0);
        // A whole box (no blocks, not offset): its far edges are cuts through
        // the ground, drawn as such.
        let at = view.at;
        let whole = view.blocks.is_empty() && at == [0; 3] && !self.kept_blocks();
        // Living things (WO28): how far each tuft stands from its support,
        // only when there's wind to sway it, and the covers by cell.
        let sway = (self.wind_speed() > 0.0).then(|| sway_heights(view));
        let covers = cover_map(&self.living.covers, &self.grade);
        let leafy = leafy_map(&self.living.foliage);
        // A cell's own colour (a plant's as it grows, charred, tinted).
        let albedo_of = |j: usize| {
            let c = &view.cells[j];
            let world_at = [(j % nx) as i32 + at[0], (j / nx % ny) as i32 + at[1], (j / (nx * ny)) as i32 + at[2]];
            let plant = if c.kind == POROUS { leafy.get(&world_at).copied() } else { None };
            let mut albedo = match plant {
                None => surface_colour(colours[c.substance as usize], c, char_lin, ash_lin),
                Some(l) => surface_colour(leafy_colour(colours[c.substance as usize], c.substance, &l, &self.grade), c, char_lin, ash_lin),
            };
            if let Some(t) = view.tint { albedo = [albedo[0] * t[0], albedo[1] * t[1], albedo[2] * t[2]] }
            albedo
        };
        let natural_at = |x: usize, y: usize, z: usize| natural(view.cells[idx(x, y, z)].substance);
        // A gentle step (view only): natural ground at (x, y, z), the top
        // of its column, whose neighbour `d` (+x or +y) is natural ground
        // the top of its own column one cell lower. Its riser is drawn
        // close to the colour on top (see `SOFT_X`), so a gentle slope of
        // 10 cm steps reads as smooth ground, not a contour map; rock,
        // walls and drops of two cells or more keep their hard edges.
        let gentle_step = |x: usize, y: usize, z: usize, d: [usize; 2]| {
            let (fx, fy) = (x + d[0], y + d[1]);
            z > 0 && fx < nx && fy < ny && !solid(x, y, z + 1) && natural_at(x, y, z)
                && !solid(fx, fy, z) && solid(fx, fy, z - 1) && natural_at(fx, fy, z - 1)
        };
        // Slope shading (see `relief`): each column's natural ground top
        // (the highest open top of soil, turf or litter, dry), and its factor.
        let ground: Vec<i32> = {
            let mut g = vec![i32::MIN; nx * ny];
            for &(i, open) in &surfaces {
                let c = &view.cells[i];
                let (x, y, z) = (i % nx, i / nx % ny, i / (nx * ny));
                let dry = z + 1 >= nz || view.cells[idx(x, y, z + 1)].water_mm <= 0.0;
                if open[2] && c.kind == SOLID && natural(c.substance) && dry { g[y * nx + x] = g[y * nx + x].max(z as i32 + 1) }
            }
            g
        };
        let mut slope_shade = relief(&ground, nx, ny);
        // Coarse blocks beside these cells take none (a kept group's blocks
        // must draw as the same blocks in one list do, whatever their
        // neighbours), so near the box's sides it fades out: no seam.
        if !view.blocks.is_empty() || view.blocks_version != 0 || self.kept_blocks() {
            for y in 0..ny { for x in 0..nx {
                let edge = x.min(y).min(nx - 1 - x).min(ny - 1 - y) as f32;
                let f = &mut slope_shade[y * nx + x];
                *f = 1.0 + (*f - 1.0) * (edge / RELIEF_FADE_CELLS).min(1.0);
            } }
        }
        // Light by surface cell, to light a gentle riser as the turf on it.
        let light_at = |j: usize| surface_cells.binary_search(&j).ok().map(|k| surface_light[k]);
        for (k, ((((&(i, open), light), own_glow), fire_lit), &sky_q)) in surfaces.iter().zip(&surface_light).zip(&surface_glow).zip(&fire_lit).zip(&sky_share).enumerate() {
            let c = &view.cells[i];
            let (x, y, z) = (i % nx, i / nx % ny, i / (nx * ny));
            let cover = if c.kind == SOLID { covers.get(&[x as i32 + at[0], y as i32 + at[1], z as i32 + at[2]]).copied().unwrap_or_default() } else { CellCovers::default() };
            // Shading hints for the top face. (Not at the foot of a gentle step.)
            let behind_above = (x > 0 && solid(x - 1, y, z + 1) && !gentle_step(x - 1, y, z + 1, [1, 0]))
                || (y > 0 && solid(x, y - 1, z + 1) && !gentle_step(x, y - 1, z + 1, [0, 1]));
            let front_open = open[0] || open[1];
            let soft = c.kind == SOLID && !(whole && (x + 1 == nx || y + 1 == ny));
            // Turf or litter on a gentle step's top: its base fills in over the
            // riser (see `tuft_colour`).
            let on_step = |d: [usize; 2]| c.kind == POROUS && natural(c.substance) && z > 0 && solid(x, y, z - 1) && gentle_step(x, y, z - 1, d);
            let flags = [
                (open[0], OPEN_X), (open[1], OPEN_Y), (open[2], OPEN_Z),
                (open[2] && behind_above, TOP_AO), (open[2] && front_open, LEDGE),
                (whole && x + 1 == nx, SECTION_X), (whole && y + 1 == ny, SECTION_Y),
                (soft && open[0] && gentle_step(x, y, z, [1, 0]) || on_step([1, 0]), SOFT_X),
                (soft && open[1] && gentle_step(x, y, z, [0, 1]) || on_step([0, 1]), SOFT_Y),
            ].iter().filter(|(on, _)| *on).fold(0, |acc, (_, bit)| acc | bit);
            let flags = if shrunk(x, y, z) { flags | SHRINK } else { flags };
            let pattern = PATTERN.get(c.substance as usize).copied().unwrap_or(0) as i32;
            let world_at = [x as i32 + at[0], y as i32 + at[1], z as i32 + at[2]];
            let plant = if c.kind == POROUS { leafy.get(&world_at).copied() } else { None };
            let mut albedo = albedo_of(i);
            // Open water lying on this top face (all of it in the column above).
            let water_mm = if open[2] && c.kind == SOLID { (z + 1..nz).map(|k| view.cells[idx(x, y, k)].water_mm).take_while(|&d| d > 0.0).sum::<f32>() } else { 0.0 };
            let (mut flags, mut reflect, mut mirror, mut open_sky) = (flags, 0.0, [0.0f32; 3], 0.0);
            // Deeper than half a cell, the water stands in the cells above
            // the bed: its surface is drawn there (below).
            // (Water that isn't a finite depth is skipped; none rises past the box.)
            let rise = if water_mm.is_finite() { ((water_mm / fv_core::substance::CELL_MM as f32).round() as usize).min(nz) } else { 0 };
            // Its surface is open to the sky, lit at least as well as the scene
            // on average, however shaded the bed is.
            if rise >= 1 { water_column(view, &colours, [x, y, z], rise, water_mm, albedo, std::array::from_fn(|k| light[k].max(mean_light[k])), sky, whole, sky_q, &mut f.blocks) }
            if water_mm > 0.0 {
                let (wet, r) = wet_surface(albedo, water_mm);
                albedo = wet;
                reflect = r;
                (mirror, open_sky) = mirrored(view, &colours, [x, y, z], sky);
                flags |= WET;
                // The far shore: a bright rim where the water meets dry
                // ground behind it (−x, −y), so a puddle's edge reads.
                let dry = |a: usize, b: usize| view.cells[idx(a, b, z)].kind == SOLID && z + 1 < nz && view.cells[idx(a, b, z + 1)].kind != SOLID && view.cells[idx(a, b, z + 1)].water_mm <= 0.0;
                if x > 0 && dry(x - 1, y) { flags |= WET_RIM_X }
                if y > 0 && dry(x, y - 1) { flags |= WET_RIM_Y }
            }
            // A gentle riser shows the colour on top of its step: the turf or
            // litter on it if any, lit as that is (`light_curve` brings the
            // ratio of their light into the albedo), else its own.
            if flags & (SOFT_X | SOFT_Y) != 0 {
                let above = idx(x, y, z + 1);
                let on_top = z + 1 < nz && view.cells[above].kind == POROUS && natural(view.cells[above].substance);
                if water_mm > 0.0 {
                    flags &= !(SOFT_X | SOFT_Y);
                } else if on_top {
                    let (a, l) = (albedo_of(above), light_at(above).unwrap_or(*light));
                    let ratio = (l.iter().sum::<f32>() / light.iter().sum::<f32>().max(1e-9)).clamp(0.5, 2.0).powf(self.light_curve);
                    // Only as much of it as is still there: turf eaten,
                    // rotted or burnt almost away (drawn as a few blades or
                    // flecks, see `tuft_colour`) leaves its riser the
                    // ground's own. (Else each step of bare ground draws as
                    // a line of the vanished turf's colour: straw, or ash's
                    // pale grey once burnt.)
                    let c_above = &view.cells[above];
                    let world_above = [x as i32 + at[0], y as i32 + at[1], z as i32 + 1 + at[2]];
                    let fill = leafy.get(&world_above).map_or(1.0, |l| l.fill as f32 / 255.0);
                    // How much turf is there: its solid against a full cell (what is
                    // left of it, and how sparse it is: `sparse` since 8a4393a).
                    let there = c_above.left.min(255 - c_above.sparse) as f32 / 255.0;
                    let cover = (there * 2.0).min(1.0) * fill;
                    mirror = std::array::from_fn(|k| albedo[k] + (a[k] * ratio - albedo[k]) * cover);
                } else {
                    mirror = albedo;
                }
            }
            // Slope shading on the ground's dry top, and on the turf or
            // litter standing on it (a few cells up: not a tree's crown).
            if water_mm <= 0.0 && natural(c.substance) {
                let col = y * nx + x;
                let top = ground[col];
                let on_ground = if c.kind == SOLID { open[2] && z as i32 + 1 == top } else { top != i32::MIN && (top..top + 3).contains(&(z as i32)) };
                if on_ground { reflect = relief_w(slope_shade[col]) }
            }
            // A glowing solid shines from its open faces (0.01 m² each).
            let faces = open.iter().filter(|o| **o).count() as f32;
            let glow = own_glow.map(|w| w / (0.01 * faces));
            // How much of the sky this cell's open faces see, for the
            // night fill: a top under open sky all, a side beside open sky
            // half, anything roofed over none.
            let sky_open = if roofs.is_empty() { 0.0 } else { sky_open(view, &roofs, [x, y, z], open) };
            // Snow lying on this top (a solid's top face, or the lower part
            // of a tuft standing on the ground), packed for the shader.
            let snow = if snow_roofs.is_empty() || water_mm > 0.0 || (c.kind == SOLID && !open[2]) { None } else {
                snow_here(&self.living.snow, &snow_roofs, [x, y, z], nx * ny, nx, c.kind == SOLID, [world_at[0], world_at[1]])
            };
            let mut living = [if c.kind == POROUS { sway.as_ref().map_or(0, |d| d[i] as u32) } else { cover.coat }, plant.map_or(cover.faces[0], |l| pack_leafy(&l, c.substance)), cover.faces[1], cover.faces[2]];
            if let Some(s) = snow {
                let crust = self.living.snow.crust as u32;
                if c.kind == SOLID { living[1] = SNOW_KIND << 24 | crust << 16 | (s.over as u32) << 8 | s.cover as u32 }
                else { living[0] = (SNOW_TUFT - crust) << 24 | (s.cover as u32) << 16 | (s.over as u32) << 8 | (living[0] & 0xff) }
            }
            let sprite = Sprite {
                cell: [x as i32 + at[0], y as i32 + at[1], z as i32 + at[2], flags | pattern << 8 | fires.as_ref().map_or(0, |f| (f.weight(y * nx + x) * 15.0).round() as i32) << FIRE_NEAR_SHIFT | if plant.is_none() && matches!(c.substance, fv_core::substance::KINDLING | fv_core::substance::WOOD) { GROWN_THIN } else { 0 }],
                albedo: [albedo[0], albedo[1], albedo[2], shown_left(c, plant.is_some())],
                // (w: 1 where open water mirrors the sky, not a bank.)
                light: [light[0].max(fill[0] * sky_open), light[1].max(fill[1] * sky_open), light[2].max(fill[2] * sky_open), with_sky_share(open_sky, if c.glow.iter().sum::<f32>() > SELF_LIT_W { 0.0 } else { sky_q })],
                glow: [glow[0], glow[1], glow[2], c.glow.iter().sum()],
                // (w: the water's reflectance when wet; on dry natural
                // ground, its slope shading, see `relief`.)
                mirror: [mirror[0], mirror[1], mirror[2], reflect],
                living,
            };
            let lsum: f32 = tick_light.get(k).unwrap_or(light).iter().sum();
            let self_lit = c.glow.iter().sum::<f32>() > SELF_LIT_W;
            if !self_lit && lsum > LIT_MIN { f.lit_light.push(lsum) }
            if shares_given && !self_lit && lsum * sky_q > LIT_MIN { f.night_lit.push(lsum * sky_q) }
            if !self_lit && open[2] { f.top_light.push(lsum) }
            // The pool the eye keys on is what the fire lights more than the
            // sky does (`keep_firelight`): moonlit or starlit ground at its
            // rim, or shaded within it, is the night's. The middle the eye
            // lifts the dark by is the night's alone: what the fire lights
            // isn't what it must read in the dark.
            // (The pool it keys on, as drawn: kept over ticks, `FireHist`,
            // so the pool shows as bright as the eye takes it to be.)
            let by_fire = *fire_lit;
            let drawn_sum: f32 = light.iter().sum();
            if adapt && !self_lit && open[2] && drawn_sum > LIT_MIN && by_fire && fires.as_ref().is_some_and(|ff| ff.weight(y * nx + x) > 0.5) { f.fire_light.push((drawn_sum, [x as i32 + at[0], y as i32 + at[1], z as i32 + at[2]])) }
            if adapt && !self_lit && lsum > 0.0 && !(by_fire && fires.as_ref().is_some_and(|ff| ff.weight(y * nx + x) > 0.0)) { f.seen_light.push((lsum, [x as i32 + at[0], y as i32 + at[1], z as i32 + at[2]])) }
            if open[2] && c.kind == SOLID { let top = z as i32 + at[2] + 1; f.floor_z = Some(f.floor_z.map_or(top, |b| b.min(top))) }
            let list = if c.kind == POROUS { &mut f.tufts } else { &mut f.blocks };
            list.push(sprite);
        }
        // Living trees' twigs and branches (WO28, view only): see `twig_sprites`.
        if !self.living.twigs.is_empty() {
            let wood = colours[fv_core::substance::WOOD as usize];
            let wood = match view.tint { Some(t) => [wood[0] * t[0], wood[1] * t[1], wood[2] * t[2]], None => wood };
            let fire_at = |j: usize| fires.as_ref().map_or(0, |f| (f.weight(j % (nx * ny)) * 15.0).round() as i32);
            f.twigs = twig_sprites(view, &self.living.twigs, wood, mean_light, &|j| light_at(j), &fire_at, &|j| surface_cells.binary_search(&j).ok().map(|k| sky_share[k]));
        }
        // Falling pieces: each cell drawn at the nearest whole cell (a piece
        // turned partway shows as quarter-turn pixel art), lit like the
        // scene's surfaces on average.
        for (pos, c) in &view.bodies {
            let xyz = [pos[0].floor() as i32 + at[0], pos[1].floor() as i32 + at[1], pos[2].floor() as i32 + at[2]];
            let pattern = PATTERN.get(c.substance as usize).copied().unwrap_or(0) as i32;
            let albedo = surface_colour(colours[c.substance as usize], c, char_lin, ash_lin);
            let glow = c.glow.map(|w| w / 0.03);
            let sprite = Sprite {
                cell: [xyz[0], xyz[1], xyz[2], OPEN_X | OPEN_Y | OPEN_Z | pattern << 8],
                albedo: [albedo[0], albedo[1], albedo[2], shown_left(c, false)],
                light: [mean_light[0], mean_light[1], mean_light[2], 0.0],
                glow: [glow[0], glow[1], glow[2], c.glow.iter().sum()],
                mirror: [0.0; 4],
                living: [0; 4],
            };
            let list = if c.kind == POROUS { &mut f.tufts } else { &mut f.blocks };
            list.push(sprite);
        }
        // Coarser parts of the world, one sprite a block, unless the caller
        // versions them: then `draw` keeps them between frames.
        if view.blocks_version == 0 {
            let looks = PlantLooks { foliage: &self.living.foliage, leafy: &leafy, grade: &self.grade, snow: &self.living.snow, columns: view.nx * view.ny };
            let b = block_sprites(&view.blocks, None, &colours, char_lin, ash_lin, sky, &looks);
            f.blocks.extend(b.solid);
            f.tufts.extend(b.tufts);
            f.lit_light.extend(b.lit);
            f.top_light.extend(b.top);
        }
        for ((&i, light), glow) in gases.iter().zip(&gas_light).zip(&gas_glow) {
            let c = &ViewCell { glow: *glow, ..view.cells[i] };
            let xyz = [(i % nx) as i32 + at[0], (i / nx % ny) as i32 + at[1], (i / (nx * ny)) as i32 + at[2]];
            gas_sprites(c, xyz, *light, &mut f);
        }
        for h in &view.haze {
            gas_sprites(&ViewCell { soot: h.soot, mist: h.mist, ..ViewCell::default() }, h.at, h.light, &mut f);
        }
        // Smoke is blended, so draw it far to near (nearer = larger x + y + z).
        f.smoke.sort_by_key(|s| s.cell[0] + s.cell[1] + s.cell[2]);
        f
    }
}

/// Living trees' twigs and branches as sprites (WO28, view only): each
/// stick from a cell's middle to its parent's ([`fv_draw::Twig`]) as two
/// halves, each a sprite of the cell it lies in, with that cell's depth
/// and light, so the leaves of a cell hide the half stick inside it and
/// the cells in front of it hide it as they hide each other. Drawn as a
/// dark line of pixels on screen (shader.wgsl `fs_twig`), as wide as the
/// wood against a pixel: thinner than one, as a fainter unbroken line.
/// Nothing for a cell drawn as solid (a trunk's wood shows as itself), for
/// wood off a thin stick's middle line, or outside the dense cells.
fn twig_sprites(view: &View, twigs: &[fv_draw::Twig], wood: [f32; 3], mean_light: [f32; 3], light_at: &dyn Fn(usize) -> Option<[f32; 3]>, fire_at: &dyn Fn(usize) -> i32, share_at: &dyn Fn(usize) -> Option<f32>) -> Vec<Sprite> {
    use fv_draw::Twig;
    let (nx, ny, nz) = (view.nx as i32, view.ny as i32, view.nz as i32);
    let at = view.at;
    let index = |c: [i32; 3]| {
        let p = [c[0] - at[0], c[1] - at[1], c[2] - at[2]];
        (p[0] >= 0 && p[1] >= 0 && p[2] >= 0 && p[0] < nx && p[1] < ny && p[2] < nz).then(|| ((p[2] * ny + p[1]) * nx + p[0]) as usize)
    };
    // A cell's light as its tuft would be lit (the smoothed light of a seen
    // surface); a cell inside the crown, the mean of its seen neighbours'
    // (one cell's own is a few random packets), else its own; in open air,
    // where the sim keeps none, the scene's mean light (as falling pieces):
    // a stand-in, not the light there.
    let light = |j: usize, c: [i32; 3]| -> [f32; 3] {
        if let Some(l) = light_at(j) { return l }
        let (mut sum, mut n) = ([0.0f32; 3], 0);
        for d in Twig::NEIGHBOURS {
            if let Some(l) = index([c[0] + d[0] as i32, c[1] + d[1] as i32, c[2] + d[2] as i32]).and_then(light_at) {
                for k in 0..3 { sum[k] += l[k] }
                n += 1;
            }
        }
        let own = view.cells[j].light;
        if n > 0 { sum.map(|v| v / n as f32) } else if own.iter().sum::<f32>() > 0.0 { own } else { mean_light }
    };
    let pattern = PATTERN[fv_core::substance::WOOD as usize] as i32;
    let mut out = Vec::new();
    // One half stick: in cell `c`, toward `d` (cells; 0 for a dot), and
    // whether it draws the pixel halfway.
    let mut half = |c: [i32; 3], d: [i32; 3], own_mid: bool, wide: f32| {
        let Some(j) = index(c) else { return };
        if view.cells[j].kind == SOLID { return }
        let l = light(j, c);
        let packed = (d[0] + 1) as u32 | ((d[1] + 1) as u32) << 2 | ((d[2] + 1) as u32) << 4;
        out.push(Sprite {
            cell: [c[0], c[1], c[2], pattern << 8 | fire_at(j) << FIRE_NEAR_SHIFT],
            albedo: [wood[0], wood[1], wood[2], wide],
            // (The night sky's share as the surface's in its cell, else
            // all of it beyond any fire's reach.)
            light: [l[0], l[1], l[2], with_sky_share(0.0, share_at(j).unwrap_or(if fire_at(j) == 0 { 1.0 } else { 0.0 }))],
            glow: [0.0; 4],
            mirror: [0.0; 4],
            living: [packed, own_mid as u32, 0, 0],
        });
    };
    for t in twigs {
        // How wide it shows, in pixels: a cell is two of them high.
        // (Figures' lengths: 10 cm times `K` is a cell.)
        let cells = t.thick_um as f32 / 100_000.0 * figures::K;
        let wide = 2.0 * cells;
        match t.parent {
            Twig::FOOT => half(t.at, [0; 3], true, wide),
            // Off a stick's middle line: real wood only when the stick is
            // as thick as the cell (else the line through its neighbours
            // stands for it).
            Twig::BESIDE => if cells >= 1.0 { half(t.at, [0; 3], true, wide) },
            p => {
                let Some(o) = Twig::NEIGHBOURS.get(p as usize) else { continue };
                let o = o.map(|v| v as i32);
                half(t.at, o, true, wide);
                half([t.at[0] + o[0], t.at[1] + o[1], t.at[2] + o[2]], o.map(|v| -v), false, wide);
            }
        }
    }
    out
}

/// Tufts more than this many cells from solid support sway as much as at it.
const SWAY_CAP: u8 = 6;

/// For every cell: how far it stands from solid support, counted in steps
/// (6-neighbour) through porous cells: 1 for a tuft touching a solid (grass
/// on soil, leaves on a branch), more out toward a crown's edge, capped at
/// [`SWAY_CAP`]; porous cells cut off from any solid get the cap. 0 for
/// everything not porous. View only.
fn sway_heights(view: &View) -> Vec<u8> {
    let (nx, ny, nz) = (view.nx, view.ny, view.nz);
    let idx = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    let mut d = vec![0u8; view.cells.len()];
    let mut queue = std::collections::VecDeque::new();
    let near = |x: usize, y: usize, z: usize| -> [Option<usize>; 6] {
        [
            (x > 0).then(|| idx(x - 1, y, z)), (x + 1 < nx).then(|| idx(x + 1, y, z)),
            (y > 0).then(|| idx(x, y - 1, z)), (y + 1 < ny).then(|| idx(x, y + 1, z)),
            (z > 0).then(|| idx(x, y, z - 1)), (z + 1 < nz).then(|| idx(x, y, z + 1)),
        ]
    };
    for z in 0..nz { for y in 0..ny { for x in 0..nx {
        let i = idx(x, y, z);
        if view.cells[i].kind != POROUS { continue }
        d[i] = SWAY_CAP;
        if near(x, y, z).iter().flatten().any(|&j| view.cells[j].kind == SOLID) { d[i] = 1; queue.push_back(i) }
    }}}
    while let Some(i) = queue.pop_front() {
        let next = d[i] + 1;
        if next >= SWAY_CAP { continue }
        for j in near(i % nx, i / nx % ny, i / (nx * ny)).into_iter().flatten() {
            if view.cells[j].kind == POROUS && d[j] > next { d[j] = next; queue.push_back(j) }
        }
    }
    d
}

/// A plant cell packed for the shader (tufts only, in `living.y`, where a
/// solid's top-face cover goes): fill (bits 0–7), drought stress (8–15),
/// new green shoots (16–23: grass past its summer, by how much of it still
/// lives, see `shoots`), and bits 24–31 all set to say it's there (a
/// cover's growth code there is 1–4). Hue is applied on the CPU (`leafy_colour`).
fn pack_leafy(l: &fv_draw::Leafy, substance: u8) -> u32 {
    l.fill as u32 | (l.stress as u32) << 8 | shoots(l, substance) << 16 | 0xff << 24
}

/// How many of a grass cell's blades past summer (hue 128 → 250 as its
/// live share falls) are drawn as fresh green shoots among the straw,
/// 0 … 255: none in fully dead grass (and none in leaves).
fn shoots(l: &fv_draw::Leafy, substance: u8) -> u32 {
    if substance != fv_core::substance::GRASS || l.hue < 128 { return 0 }
    (250u32.saturating_sub(l.hue as u32) * 255 / 122).min(255)
}

/// A grass or leaf cell's colour (linear) as a plant: `base` (the
/// substance's own, graded) is its summer green.
/// - hue 0 → 48: fresh spring green → summer; 48 → 128: into autumn
///   (leaves: yellow, orange or red, picked per cell; grass: straw yellow);
///   128 → 255: to dead brown (leaves) or bleached straw (grass). Each cell
///   runs a little ahead or behind (±14 hue), so a crown turns unevenly.
/// - stress (drought): duller, olive-tan and a little darker.
fn leafy_colour(base: [f32; 3], substance: u8, l: &fv_draw::Leafy, grade: &Grade) -> [f32; 3] {
    let h = {
        let mut s = (l.at[0] as u32).wrapping_mul(0x9E37_79B1) ^ (l.at[1] as u32).wrapping_mul(0x85EB_CA77) ^ (l.at[2] as u32).wrapping_mul(0xC2B2_AE3D);
        s ^= s >> 15; s = s.wrapping_mul(0x2C1B_3C6D); s ^= s >> 13; s
    };
    let lin = |c: [u8; 3]| srgb_to_linear(grade.apply(c));
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] { std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t.clamp(0.0, 1.0)) };
    let grass = substance == fv_core::substance::GRASS;
    let spring = lin(if grass { [124, 176, 62] } else { [118, 168, 58] });
    let autumn = if grass { lin([182, 162, 100]) } else {
        lin(match h % 7 { 0 | 1 | 2 => [206, 166, 44], 3 | 4 => [206, 112, 36], 5 => [170, 56, 34], _ => [150, 150, 52] })
    };
    // (Grass: tawny in autumn, then a pale wheat buff, last year's
    // bleached straw, not yellow.)
    let dead = lin(if grass { [190, 170, 118] } else { [112, 80, 50] });
    let hue = (l.hue as f32 + ((h >> 8) % 29) as f32 - 14.0).clamp(0.0, 255.0);
    let c = if hue < 48.0 { mix(spring, base, hue / 48.0) } else if hue < 128.0 { mix(base, autumn, (hue - 48.0) / 80.0) } else { mix(autumn, dead, (hue - 128.0) / 127.0) };
    let s = l.stress as f32 / 255.0;
    let grey = (c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722) * 0.95;
    // Drought: towards a dull olive-tan (chlorophyll fading, the leaf's
    // pale underside showing as it curls), a little darker.
    // (Grass: toward a paler, greyer tan; dry straw isn't olive.)
    let tan = if grass { [grey * 1.08, grey, grey * 0.8] } else { [grey * 1.15, grey, grey * 0.6] };
    let dull = mix(c, tan, 0.6 * s);
    dull.map(|v| v * (1.0 - 0.1 * s))
}

/// A cover packed for the shader: amount (bits 0–7), depth (8–15), wet
/// (16–23), growth + 1 (24–31: 1 moss, 2 lichen, 3 mould, 4 algae, 5 fur).
fn pack_cover(c: &fv_draw::Cover) -> u32 {
    use fv_draw::Growth::*;
    let g = match c.growth { Moss => 1, Lichen => 2, Mould => 3, Algae => 4, Fur { .. } => 5 };
    c.amount as u32 | (c.depth as u32) << 8 | (c.wet as u32) << 16 | g << 24
}

/// Snow lying (WO28, view only; `fv_draw::Snow`). A solid's top under open
/// sky gets it in its top cover slot (`living.y`): kind `SNOW_KIND` in bits
/// 24–31, crust bit 16, `over` bits 8–15, `cover` bits 0–7 (it hides any
/// moss or lichen on that top). A tuft standing on the ground gets it in
/// `living.x` above its sway byte: `SNOW_TUFT` (fresh) or one less (crust)
/// in bits 24–31, `cover` 16–23, `over` 8–15. Far land (coarse blocks,
/// `block_snow`): a solid's top sets bit 17 and carries the mean depth, mm,
/// in bits 0–15; a grass block carries it in `living.x` bits 8–23.
const SNOW_KIND: u32 = 6;
const SNOW_TUFT: u32 = 0xfe;
/// The depth at which snow covers the ground whole, mm: thinner snow lies
/// in patches between grass and clods, the share covered rising with depth
/// (as the square root, a little faster, so a centimetre already reads).
/// [U] a look: field photographs show most short turf hidden by about 5 cm.
const SNOW_FULL_MM: f32 = 50.0;
/// The size of lying snow's patches, metres, and how much deeper or
/// shallower than its mean it lies in them (± share): wind and sun leave it
/// uneven, so it thins and goes in patches as it melts, not evenly; the
/// thinner it is, the more of it is patches (all of it below about 1 cm,
/// a third by 6 cm). [U] a look.
const SNOW_PATCH_M: f32 = 0.6;
const SNOW_PATCH_THIN: f32 = 1.0;
const SNOW_PATCH_DEEP: f32 = 0.35;
const SNOW_PATCH_FADE_MM: f32 = 80.0;

/// Snow on one cell: how much of its top is covered (0 … 255, 255 whole)
/// and how far up this cell it reaches (0 … 255 of a cell).
#[derive(Copy, Clone, Debug, PartialEq)]
struct SnowHere { cover: u8, over: u8 }

/// The snow on the cell `at` of the view (a solid's top, or a tuft), with
/// `roofs` from [`roofs`]: none under a roof (a solid higher in the
/// column), nor on a tuft not standing on the ground. `world` is the
/// cell's world x, y (its patches are the world's, so they hold still as
/// the camera moves).
fn snow_here(snow: &fv_draw::Snow, roofs: &[usize], at: [usize; 3], columns: usize, nx: usize, solid: bool, world: [i32; 2]) -> Option<SnowHere> {
    let [x, y, z] = at;
    let col = y * nx + x;
    let d = snow.at(col, columns) as f32;
    if d <= 0.0 { return None }
    let top = roofs[col];
    // A solid: only the column's highest. A tuft: at or above it.
    if (solid && z + 1 != top) || (!solid && z < top) { return None }
    let local = snow_local(d, world);
    let cell_mm = fv_core::substance::CELL_MM as f32;
    let up = if solid { 0.0 } else { (z - top) as f32 * cell_mm };
    let over = ((local - up) / cell_mm).clamp(0.0, 1.0);
    if !solid && over <= 0.0 { return None }
    let cover = snow_cover(local);
    Some(SnowHere { cover: (cover * 255.0).round() as u8, over: (over * 255.0).round() as u8 })
}

/// The depth lying over the world column `world`, mm, where the mean is
/// `d`: deeper and shallower in patches, the more so the thinner it is.
fn snow_local(d: f32, world: [i32; 2]) -> f32 {
    let spread = (1.1 - d / SNOW_PATCH_FADE_MM).clamp(SNOW_PATCH_DEEP, SNOW_PATCH_THIN);
    d * (1.0 + spread * snow_patch(world))
}

/// The share of a top covered by snow `local` mm deep (see `SNOW_FULL_MM`).
fn snow_cover(local: f32) -> f32 { (local / SNOW_FULL_MM).clamp(0.0, 1.0).sqrt() }

/// The mean depth lying over far land (WO28), mm: a coarse block carries
/// it, and the shader works out each pixel's column's cover from it with
/// the same patches as the near cells (shader.wgsl `snow_local`,
/// `top_column`), so near and far meet without a seam. Per-column depths
/// are the view's, which far land lies outside: it takes their mean.
fn block_snow(snow: &fv_draw::Snow, columns: usize) -> Option<f32> {
    // (A list that fits neither shape draws nothing, near or far.)
    let d = match snow.depth_mm.len() { 1 => snow.depth_mm[0] as f32, n if n == columns && n > 0 => snow.depth_mm.iter().map(|&v| v as f32).sum::<f32>() / n as f32, _ => return None };
    (d > 0.0).then_some(d)
}

/// Where lying snow is deeper or shallower than its mean (−1 … 1): a
/// smooth value noise over the world's x, y in metres (patches about
/// `SNOW_PATCH_M` across, whatever the cell size), two octaves.
fn snow_patch(world: [i32; 2]) -> f32 {
    // Cells to metres: a cell is 0.1 m / K.
    let m = 0.1 / figures::K;
    let p = [world[0] as f32 * m / SNOW_PATCH_M, world[1] as f32 * m / SNOW_PATCH_M];
    let n = 0.7 * value_noise(p, 0x51) + 0.3 * value_noise([p[0] * 2.3 + 7.1, p[1] * 2.3 + 3.7], 0x52);
    // (Two octaves sit mostly in 0.25 … 0.75: stretched to about ±1.)
    ((n - 0.5) * 2.6).clamp(-1.0, 1.0)
}

/// A smooth noise in 0 … 1 over the plane, unit cells (smoothstepped).
fn value_noise(p: [f32; 2], seed: u32) -> f32 {
    let (i, j) = (p[0].floor(), p[1].floor());
    let (fx, fy) = (p[0] - i, p[1] - j);
    let (u, v) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let h = |a: i32, b: i32| {
        let mut k = (a as u32).wrapping_mul(0x9e37_79b1) ^ (b as u32).wrapping_mul(0x85eb_ca77) ^ seed.wrapping_mul(0xc2b2_ae3d);
        k ^= k >> 15; k = k.wrapping_mul(0x2c1b_3c6d); k ^= k >> 12; k = k.wrapping_mul(0x297a_2d39); k ^= k >> 15;
        (k & 0xffff) as f32 / 65535.0
    };
    let (i, j) = (i as i32, j as i32);
    let a = h(i, j) + (h(i + 1, j) - h(i, j)) * u;
    let b = h(i, j + 1) + (h(i + 1, j + 1) - h(i, j + 1)) * u;
    a + (b - a) * v
}

/// The covers on one cell, as the shader gets them: the top, +y and +x
/// faces (`living.y`, `.z`, `.w`), and a fur coat's colour for `living.x`
/// (sRGB, graded, in bits 8–31; 0 for none). A solid cell's `living.x` is
/// otherwise 0 (its low byte is a tuft's sway, and only a coarse block
/// keeps plant fill above that), so the coat's three bytes fit there
/// whole: one coat a cell, as one animal's flesh is.
#[derive(Copy, Clone, Default)]
struct CellCovers { faces: [u32; 3], coat: u32, coat_amount: u8 }

/// The covers by world cell, on the faces this camera sees (top, +y, +x,
/// in the shader's face order); bottom, −x and −y faces never show. Two on
/// one face: the one covering more.
///
/// Fur goes first at the body's edges: a fur cell with fewer furred cells
/// beside it (of its four sides) is drawn with less coat left, the more so
/// the less there is (none at all when the coat is whole).
fn cover_map(covers: &[fv_draw::Cover], grade: &Grade) -> std::collections::HashMap<[i32; 3], CellCovers> {
    let furred: std::collections::HashSet<[i32; 3]> = covers.iter().filter(|c| matches!(c.growth, fv_draw::Growth::Fur { .. }) && c.amount > 0).map(|c| c.at).collect();
    let mut m: std::collections::HashMap<[i32; 3], CellCovers> = std::collections::HashMap::new();
    for c in covers {
        let slot = match c.face { fv_draw::Face::Top => 0, fv_draw::Face::PlusY => 1, fv_draw::Face::PlusX => 2, _ => continue };
        if c.amount == 0 { continue }
        let mut c = *c;
        if let fv_draw::Growth::Fur { .. } = c.growth {
            let [x, y, z] = c.at;
            let bare = [[x.wrapping_add(1), y, z], [x.wrapping_sub(1), y, z], [x, y.wrapping_add(1), z], [x, y.wrapping_sub(1), z]].iter().filter(|n| !furred.contains(*n)).count() as f32 / 4.0;
            let a = c.amount as f32 / 255.0;
            c.amount = ((a * (1.0 - 0.5 * (1.0 - a) * bare)) * 255.0).round().clamp(1.0, 255.0) as u8;
        }
        let e = m.entry(c.at).or_default();
        if e.faces[slot] & 0xff < c.amount as u32 { e.faces[slot] = pack_cover(&c) }
        if let fv_draw::Growth::Fur { coat } = c.growth {
            if c.amount >= e.coat_amount {
                let [r, g, b] = grade.apply(coat);
                e.coat = (r as u32) << 8 | (g as u32) << 16 | (b as u32) << 24;
                e.coat_amount = c.amount;
            }
        }
    }
    m
}

/// A view's coarse blocks as sprites (all three faces drawn: the depth
/// test hides what's covered), lit as the caller says, and their light for
/// the exposure.
struct BlockSprites { solid: Vec<Sprite>, tufts: Vec<Sprite>, lit: Vec<f32>, top: Vec<f32>, far: Vec<far_sample::Entry> }

/// The plant looks blocks are drawn with: the list, by cell, and the
/// grade their colours go through.
struct PlantLooks<'a> { foliage: &'a [fv_draw::Leafy], leafy: &'a LeafyMap, grade: &'a Grade, snow: &'a fv_draw::Snow, columns: usize }

/// `far`: each block's light as shares (lit by the shader).
fn block_sprites(blocks: &[Block], far: Option<&[fv_draw::far_light::Shares]>, colours: &[[f32; 3]], char_lin: [f32; 3], ash_lin: [f32; 3], sky: [f32; 3], looks: &PlantLooks) -> BlockSprites {
    let mut out = BlockSprites { solid: Vec::with_capacity(blocks.len()), tufts: Vec::new(), lit: Vec::with_capacity(blocks.len()), top: Vec::with_capacity(blocks.len()), far: Vec::new() };
    let plants = block_plants(blocks, looks.foliage, looks.leafy);
    for (i, (b, plant)) in blocks.iter().zip(plants).enumerate() {
        let c = &b.cell;
        let pattern = PATTERN.get(c.substance as usize).copied().unwrap_or(0) as i32;
        // Grass or leaves with plant looks inside the block: their mean
        // colour (season, drought), as the cells draw near by.
        // (A single solid cell takes no plant look, as near by.)
        let plant = plant.filter(|_| c.kind == POROUS || b.size > 1);
        let base = plant.as_ref().map_or(colours[c.substance as usize], |p| p.colour(colours[c.substance as usize], c.substance, looks.grade));
        let a = surface_colour(base, c, char_lin, ash_lin);
        let mut albedo = [a[0] * b.tint[0], a[1] * b.tint[1], a[2] * b.tint[2]];
        let open = [b.faces & FACE_X != 0, b.faces & FACE_Y != 0, b.faces & FACE_Z != 0];
        let mut flags = [(open[0], OPEN_X), (open[1], OPEN_Y), (open[2], OPEN_Z), (open[2] && b.faces & FACE_TOP_SHADED != 0, TOP_AO), (open[2] && (open[0] || open[1]), LEDGE)]
            .iter().filter(|(on, _)| *on).fold(0, |acc, (_, bit)| acc | bit);
        // Partly gone with its top open: smaller, as a cell is.
        if open[2] && shrinks(c, None) { flags |= SHRINK }
        // Open water on its top: wet, mirroring the sky.
        let (mut reflect, mut mirror) = (0.0, [0.0f32; 3]);
        if open[2] && c.kind == SOLID && c.water_mm > 0.0 {
            let (wet, r) = wet_surface(albedo, c.water_mm);
            albedo = wet;
            reflect = r;
            mirror = sky;
            flags |= WET;
        }
        // (A block's water is taken to mirror the sky: light.w 1.)
        let open_sky = if flags & WET != 0 { 1.0 } else { 0.0 };
        let faces = open.iter().filter(|o| **o).count().max(1) as f32;
        let glow = c.glow.map(|w| w / (0.01 * faces));
        let sprite = Sprite {
            cell: [b.at[0], b.at[1], b.at[2], flags | pattern << 8 | (b.size.max(1) as i32) << 16],
            albedo: [albedo[0], albedo[1], albedo[2], shown_left(c, plant.is_some())],
            light: match far { Some(s) => far_sprite_light(&s[i], open_sky > 0.0), None => [c.light[0], c.light[1], c.light[2], with_sky_share(open_sky, if c.glow.iter().sum::<f32>() > SELF_LIT_W { 0.0 } else { 1.0 })] },
            glow: [glow[0], glow[1], glow[2], c.glow.iter().sum()],
            mirror: [mirror[0], mirror[1], mirror[2], reflect],
            // A tuft block is as full as its plants on average (a solid's
            // `living.y` is its top's cover, so solids get colour only).
            living: match (&plant, c.kind == POROUS) {
                (Some(p), true) => [0, pack_leafy(&p.mean(), c.substance), 0, 0],
                // A solid's fill goes in `living.x` above its low byte
                // (the sway's, which a solid never has).
                (Some(p), false) => { let m = p.mean(); [(m.fill as u32) << 8 | (m.stress as u32) << 16 | 0xff << 24, 0, 0, 0] }
                _ => [0; 4],
            },
        };
        // Snow lying on its open top (far land, view only): the share of
        // its top the near cells would show covered (`block_snow`).
        let mut sprite = sprite;
        if open[2] && flags & WET == 0 && (c.kind == SOLID || c.substance == fv_core::substance::GRASS) {
            if let Some(d) = block_snow(looks.snow, looks.columns) {
                let crust = looks.snow.crust as u32;
                let d = d.round().clamp(1.0, 65535.0) as u32;
                if c.kind == SOLID { sprite.living[1] = SNOW_KIND << 24 | 1 << 17 | crust << 16 | d }
                else { sprite.living[0] = (SNOW_TUFT - crust) << 24 | d << 8 }
            }
        }
        // Far blocks' light changes with the sky: the exposure takes it
        // from a sample of them each frame (far_sample.rs), not from here.
        if let Some(s) = far {
            out.far.push(far_sample::Entry::new(s[i], open[2]));
        } else {
            let lsum: f32 = c.light.iter().sum();
            if lsum > LIT_MIN { out.lit.push(lsum) }
            if open[2] { out.top.push(lsum) }
        }
        if c.kind == POROUS { out.tufts.push(sprite) } else { out.solid.push(sprite) }
    }
    out
}

/// Plant looks by world cell.
type LeafyMap = std::collections::HashMap<[i32; 3], fv_draw::Leafy>;

fn leafy_map(foliage: &[fv_draw::Leafy]) -> LeafyMap { foliage.iter().map(|l| (l.at, *l)).collect() }

/// The snow lying, as a print for [`foliage_print`]'s (0 for none).
fn snow_print(snow: &fv_draw::Snow) -> u64 {
    if !snow.any() { return 0 }
    snow.depth_mm.iter().fold(0x84222325cbf29ce4u64 ^ snow.crust as u64, |h, &d| (h ^ d as u64).wrapping_mul(0x100_0000_01b3)).rotate_left(17) | 1
}

/// A cheap print of the plant looks (has any changed?); 0 for none.
fn foliage_print(foliage: &[fv_draw::Leafy]) -> u64 {
    if foliage.is_empty() { return 0 }
    foliage.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, l| {
        let w = (l.at[0] as u32 as u64) ^ (l.at[1] as u32 as u64) << 21 ^ (l.at[2] as u32 as u64) << 42;
        let v = l.hue as u64 | (l.stress as u64) << 8 | (l.fill as u64) << 16 | (l.litter as u64) << 24;
        ((h ^ w).wrapping_mul(0x100_0000_01b3) ^ v).wrapping_mul(0x100_0000_01b3)
    }) | 1
}

/// A block that can take plant looks: grass or leaves.
fn plant_block(b: &Block) -> bool {
    use fv_core::substance::{GRASS, LEAVES};
    matches!(b.cell.substance, GRASS | LEAVES)
}

/// The plant cells inside one block: their looks summed.
#[derive(Default)]
struct BlockPlant { n: u32, hue: u32, stress: u32, fill: u32, litter: u32, cells: Vec<fv_draw::Leafy> }

/// Enough cells to average a block's colour over (each cell's own autumn
/// colour differs); more add nothing that shows.
const BLOCK_PLANT_CELLS: usize = 64;

impl BlockPlant {
    fn add(&mut self, l: &fv_draw::Leafy) {
        self.n += 1; self.hue += l.hue as u32; self.stress += l.stress as u32; self.fill += l.fill as u32; self.litter += l.litter as u32;
        self.cells.push(*l);
    }
    /// Put its cells in world order and keep an even spread of at most
    /// `BLOCK_PLANT_CELLS`: the same plants give the same colour however
    /// they were found (a whole view's blocks or one kept group's).
    fn finish(&mut self) {
        self.cells.sort_unstable_by_key(|l| l.at);
        let n = self.cells.len();
        if n > BLOCK_PLANT_CELLS { self.cells = (0..BLOCK_PLANT_CELLS).map(|i| self.cells[i * n / BLOCK_PLANT_CELLS]).collect() }
    }
    fn mean(&self) -> fv_draw::Leafy {
        let m = |v: u32| (v as f32 / self.n as f32).round() as u8;
        fv_draw::Leafy { at: self.cells[0].at, hue: m(self.hue), stress: m(self.stress), fill: m(self.fill), litter: m(self.litter) }
    }
    /// The mean of its cells' plant colours.
    fn colour(&self, base: [f32; 3], substance: u8, grade: &Grade) -> [f32; 3] {
        let sum = self.cells.iter().fold([0.0f32; 3], |a, l| { let c = leafy_colour(base, substance, l, grade); [a[0] + c[0], a[1] + c[1], a[2] + c[2]] });
        sum.map(|v| v / self.cells.len() as f32)
    }
}

/// For each block of grass or leaves, the plant looks of the cells it
/// stands for (none listed: `None`, drawn from its substance). (One look
/// a cell, as `leafy` has them.)
fn block_plants(blocks: &[Block], foliage: &[fv_draw::Leafy], leafy: &LeafyMap) -> Vec<Option<BlockPlant>> {
    let mut out: Vec<Option<BlockPlant>> = blocks.iter().map(|_| None).collect();
    if leafy.is_empty() { return out }
    // Blocks usually sit on a grid of their size: find each plant cell's
    // block by rounding down to it. Any that don't are walked cell by cell,
    // and so are all of them when that's fewer lookups (a kept group's few
    // blocks against a whole valley's plants).
    let mut grid: std::collections::HashMap<(u8, [i32; 3]), usize> = std::collections::HashMap::new();
    let mut lattice: Vec<(u8, [i32; 3])> = Vec::new();
    let mut walk = Vec::new();
    let mut volume = 0usize;
    for (i, b) in blocks.iter().enumerate() {
        if !plant_block(b) { continue }
        let s = b.size.max(1);
        volume += (s as usize).pow(3);
        let off = b.at.map(|v| v.rem_euclid(s as i32));
        let o = match lattice.iter().find(|(k, _)| *k == s) { Some(&(_, o)) => o, None => { lattice.push((s, off)); off } };
        if off == o { grid.insert((s, b.at), i); } else { walk.push(i) }
    }
    if volume <= foliage.len() * lattice.len() {
        walk.extend(grid.drain().map(|(_, i)| i));
    } else {
        for l in foliage {
            for &(s, o) in &lattice {
                let at: [i32; 3] = std::array::from_fn(|k| l.at[k] - (l.at[k] - o[k]).rem_euclid(s as i32));
                if let Some(&i) = grid.get(&(s, at)) { out[i].get_or_insert_with(BlockPlant::default).add(l) }
            }
        }
    }
    for i in walk {
        let (b, s) = (&blocks[i], blocks[i].size.max(1) as i32);
        for z in 0..s { for y in 0..s { for x in 0..s {
            if let Some(l) = leafy.get(&[b.at[0] + x, b.at[1] + y, b.at[2] + z]) { out[i].get_or_insert_with(BlockPlant::default).add(l) }
        }}}
    }
    for p in out.iter_mut().flatten() { p.finish() }
    out
}

/// Groups to a chunk: each chunk is one GPU buffer, sent again whole when
/// any of its groups changes.
const BLOCK_CHUNK: u32 = 64;

/// Coarse blocks kept by group ([`Renderer::set_block_group`]): each
/// group's sprites, its chunk's buffer, and every kept block's light
/// sorted (for the exposure), kept exact as groups come and go.
#[derive(Default)]
struct BlockGroups {
    /// Groups set since the last frame: their blocks, and the blocks'
    /// light as shares (none: their own light).
    staged: std::collections::BTreeMap<u32, (Vec<Block>, Vec<fv_draw::far_light::Shares>)>,
    groups: std::collections::BTreeMap<u32, BlockSprites>,
    /// The blocks of the kept groups that hold grass or leaves, or have an
    /// open top, to make again when the plant looks or the snow change.
    plants: std::collections::BTreeMap<u32, (Vec<Block>, Vec<fv_draw::far_light::Shares>)>,
    /// The plant looks they were made with ([`foliage_print`]).
    foliage: u64,
    chunks: std::collections::BTreeMap<u32, ChunkBuf>,
    lit: Vec<f32>,
    top: Vec<f32>,
    /// Each group's depth keys, lowest and highest (x + y + z, as
    /// `View::blocks` are counted), set as soon as it's set.
    extent: std::collections::BTreeMap<u32, (i32, i32)>,
    /// Each group's blocks as cover over the figures, set with it.
    cover: std::collections::BTreeMap<u32, figures::Cover>,
    /// Each group's blocks' tops, as the ground figures stand on (lit).
    ground: std::collections::BTreeMap<u32, figures::Ground>,
    /// The far blocks lit by shares, for the exposure's sample.
    far: far_sample::FarSample,
}

struct ChunkBuf { buf: wgpu::Buffer, solid: u32, tufts: u32 }

/// The lowest and highest depth keys of `blocks` (None for none), as
/// `Renderer::draw` counts `View::blocks`.
fn block_extent(blocks: &[Block]) -> Option<(i32, i32)> {
    blocks.iter().map(|b| { let k = b.at[0] + b.at[1] + b.at[2]; (k, k + 3 * b.size as i32) }).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

impl BlockGroups {
    /// Stage again every kept group holding grass or leaves (unless a newer
    /// list for it is staged already): the plant looks changed. At most
    /// once a tick, as the looks change; groups without plants stay.
    fn restage_plants(&mut self) {
        for (g, blocks) in std::mem::take(&mut self.plants) { self.staged.entry(g).or_insert(blocks); }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, colours: &[[f32; 3]], char_lin: [f32; 3], ash_lin: [f32; 3], sky: [f32; 3], looks: &PlantLooks) {
        let (mut gone_lit, mut gone_top, mut new_lit, mut new_top) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut dirty = std::collections::BTreeSet::new();
        for (g, (blocks, far)) in std::mem::take(&mut self.staged) {
            if let Some(old) = self.groups.remove(&g) { gone_lit.extend(old.lit); gone_top.extend(old.top) }
            if blocks.is_empty() {
                self.far.set(g, Vec::new());
            } else {
                let mut b = block_sprites(&blocks, (!far.is_empty()).then_some(&far[..]), colours, char_lin, ash_lin, sky, looks);
                new_lit.extend_from_slice(&b.lit);
                new_top.extend_from_slice(&b.top);
                self.far.set(g, std::mem::take(&mut b.far));
                self.groups.insert(g, b);
            }
            // (And any with an open top, for when the snow changes.)
            if blocks.iter().any(|b| plant_block(b) || b.faces & FACE_Z != 0) { self.plants.insert(g, (blocks, far)); } else { self.plants.remove(&g); }
            dirty.insert(g / BLOCK_CHUNK);
        }
        for v in [&mut gone_lit, &mut gone_top, &mut new_lit, &mut new_top] { v.sort_unstable_by(|a, b| a.total_cmp(b)) }
        self.lit = merge_sorted(&remove_sorted(&self.lit, &gone_lit), &new_lit);
        self.top = merge_sorted(&remove_sorted(&self.top, &gone_top), &new_top);
        for c in dirty {
            let range = c * BLOCK_CHUNK..(c + 1) * BLOCK_CHUNK;
            let members: Vec<&BlockSprites> = self.groups.range(range).map(|(_, b)| b).collect();
            let (solid, tufts): (usize, usize) = members.iter().fold((0, 0), |a, b| (a.0 + b.solid.len(), a.1 + b.tufts.len()));
            if solid + tufts == 0 { self.chunks.remove(&c); continue }
            let mut all: Vec<Sprite> = Vec::with_capacity(solid + tufts);
            for b in &members { all.extend_from_slice(&b.solid) }
            for b in &members { all.extend_from_slice(&b.tufts) }
            let bytes: &[u8] = bytemuck::cast_slice(&all);
            // Reuse the chunk's buffer when it's big enough.
            let reuse = self.chunks.get(&c).filter(|k| k.buf.size() >= bytes.len() as u64).map(|k| k.buf.clone());
            let buf = reuse.unwrap_or_else(|| device.create_buffer(&wgpu::BufferDescriptor { label: Some("block chunk"), size: (bytes.len() as u64).next_power_of_two().max(64), usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }));
            queue.write_buffer(&buf, 0, bytes);
            self.chunks.insert(c, ChunkBuf { buf, solid: solid as u32, tufts: tufts as u32 });
        }
    }
}

/// A far block's `Sprite::light`: its shares as sent (x the sun's three
/// traces, latest + 256 × the one before + 65 536 × the one before that,
/// exact in an f32), and its faces, whether it's wet and whether its
/// latest trace is an odd sweep's in w, below 0 (shader.wgsl `far_lit`):
/// the shader lights it with the sky each frame.
fn far_sprite_light(s: &fv_draw::far_light::Shares, wet: bool) -> [f32; 4] {
    let sun = s.sun as u32 + 256 * s.was as u32 + 65_536 * s.older as u32;
    [sun as f32, s.sky as f32, s.moon as f32, -(1.0 + (s.faces & 63) as f32 + if wet { 64.0 } else { 0.0 } + if s.odd { 128.0 } else { 0.0 })]
}

/// The far land's light from the sim's `sky` (`fv_draw::far_light`).
pub fn far_light(sky: &Sky) -> fv_draw::far_light::FarLight {
    fv_draw::far_light::FarLight::of(&fv_draw::far_light::SkyIn { sun_w_m2: sky.sun_w_m2, sun_dir: sky.sun_dir, sky_w_m2: sky.sky_w_m2, moon_uw_m2: sky.moon_uw_m2, moon_dir: sky.moon_dir })
}

/// Two sorted lists as one (by `total_cmp`).
fn merge_sorted(a: &[f32], b: &[f32]) -> Vec<f32> {
    let mut out = Vec::with_capacity(a.len() + b.len());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() { if b[j].total_cmp(&a[i]).is_lt() { out.push(b[j]); j += 1 } else { out.push(a[i]); i += 1 } }
    out.extend_from_slice(&a[i..]);
    out.extend_from_slice(&b[j..]);
    out
}

/// Sorted `a` without one copy of each value of sorted `gone` (bit for bit).
fn remove_sorted(a: &[f32], gone: &[f32]) -> Vec<f32> {
    let mut out = Vec::with_capacity(a.len());
    let mut j = 0;
    for &v in a {
        while j < gone.len() && gone[j].total_cmp(&v).is_lt() { j += 1 }
        if j < gone.len() && gone[j].to_bits() == v.to_bits() { j += 1 } else { out.push(v) }
    }
    out
}

/// A view's coarse blocks kept on the GPU between frames ([`View::blocks_version`]).
struct BlockCache { version: u64, foliage: u64, buf: wgpu::Buffer, solid: u32, tufts: u32, lit: Vec<f32>, top: Vec<f32> }

/// The height above each column's highest solid cell (cells; x fastest):
/// what stands at or above it is under open sky.
fn roofs(view: &View) -> Vec<usize> {
    let (nx, ny, nz) = (view.nx, view.ny, view.nz);
    let mut r = vec![0; nx * ny];
    for y in 0..ny { for x in 0..nx {
        r[y * nx + x] = (0..nz).rev().find(|&z| view.cells[(z * ny + y) * nx + x].kind == SOLID).map_or(0, |z| z + 1);
    }}
    r
}

/// How much open sky the camera-side faces `open` of the cell `at` see: 1
/// for a top under open sky, ½ for a side beside an open column, else 0.
fn sky_open(view: &View, roofs: &[usize], at: [usize; 3], open: [bool; 3]) -> f32 {
    let [x, y, z] = at;
    // Past the box's edge the cell's own column stands in, so the world's
    // cut sides (underground) see no sky.
    let clear = |a: usize, b: usize| { let (a, b) = if a >= view.nx || b >= view.ny { (x, y) } else { (a, b) }; roofs[b * view.nx + a] <= z };
    if open[2] && roofs[y * view.nx + x] <= z + 1 { 1.0 }
    else if (open[0] && clear(x + 1, y)) || (open[1] && clear(x, y + 1)) { 0.5 }
    else { 0.0 }
}

/// The light (summed bands) the open sky alone gives a top face: the mean
/// over the tops under open sky, unlit ones counted (the sim's moonlight
/// and dusk light come as sparse packets), in tiles of 8 × 8 columns, and
/// the median of the tiles, so a fire's light, on a few, doesn't count.
fn night_fill(view: &View, cells: &[usize], light: &[[f32; 3]], roofs: &[usize]) -> f32 {
    const TILE: usize = 8;
    let (tx, ty) = (view.nx.div_ceil(TILE), view.ny.div_ceil(TILE));
    let mut tiles = vec![(0.0f32, 0u32); tx * ty];
    for (&i, l) in cells.iter().zip(light) {
        let c = &view.cells[i];
        let (x, y, z) = (i % view.nx, i / view.nx % view.ny, i / (view.nx * view.ny));
        if c.glow.iter().sum::<f32>() > SELF_LIT_W || roofs[y * view.nx + x] != z + 1 { continue }
        let t = &mut tiles[(y / TILE) * tx + x / TILE];
        t.0 += l.iter().sum::<f32>();
        t.1 += 1;
    }
    let means: Vec<f32> = tiles.iter().filter(|t| t.1 >= (TILE * TILE / 4) as u32).map(|t| t.0 / t.1 as f32).collect();
    percentile(&means, 0.5)
}

/// Clamp each listed cell's light to `SPECKLE_RATIO` × the mean of its listed
/// neighbours, but never below `floor` (W/m²). Also gives what was taken off
/// the lone packets: the cells clamped to `floor` itself, their neighbours
/// all but dark.
fn despeckle(view: &View, cells: &[usize], values: Vec<[f32; 3]>, floor: f32, by_kind: bool) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let (nx, ny, nz) = (view.nx as isize, view.ny as isize, view.nz as isize);
    let mut slot = vec![u32::MAX; view.cells.len()];
    for (k, &i) in cells.iter().enumerate() { slot[i] = k as u32 }
    cells.iter().enumerate().map(|(k, &i)| {
        let (x, y, z) = (i as isize % nx, i as isize / nx % ny, i as isize / (nx * ny));
        let (mut sum, mut n) = (0.0f32, 0.0f32);
        for dz in -1..=1 { for dy in -1..=1 { for dx in -1..=1 {
            let (a, b, c) = (x + dx, y + dy, z + dz);
            if (dx, dy, dz) == (0, 0, 0) || a < 0 || b < 0 || c < 0 || a >= nx || b >= ny || c >= nz { continue }
            let j = ((c * ny + b) * nx + a) as usize;
            let s = slot[j];
            if s == u32::MAX || (by_kind && view.cells[j].kind != view.cells[i].kind) { continue }
            sum += values[s as usize].iter().sum::<f32>();
            n += 1.0;
        }}}
        let own: f32 = values[k].iter().sum();
        let near = SPECKLE_RATIO * sum / n.max(1.0);
        let limit = near.max(floor);
        if own <= limit { return (values[k], [0.0; 3]) }
        let kept = values[k].map(|v| v * limit / own);
        (kept, if near < floor { std::array::from_fn(|b| values[k][b] - kept[b]) } else { [0.0; 3] })
    }).unzip()
}

/// A sprite's `light.w`: how much of the sky its face sees (0 … 1), with
/// the share of its light that is the night sky's (0 … 1, in
/// `SKY_SHARE_STEPS`) packed above it: w = open + 2 × steps (light.wgsl
/// `sky_share`). Beside a fire, an eye adapted to the night sees that
/// share as it would without the fire, as it does looking away from it.
fn with_sky_share(open: f32, share: f32) -> f32 { open.clamp(0.0, 1.0) + 2.0 * (share.clamp(0.0, 1.0) * SKY_SHARE_STEPS).round() }
const SKY_SHARE_STEPS: f32 = 63.0;

/// A fire's light on the surfaces about it, kept over ticks (view only).
/// The sim lights them with whole packets (about 1 W/m² each): a cell a
/// metre out catches one about every 17 ticks, two metres out one in 100,
/// and none between; and which glowing column is a cell's nearest, so how
/// it is pooled (`keep_firelight`), changes as the flames do. Drawn as it
/// comes, the ground round a fire flickers far more than the fire. So each
/// surface the fire pools keeps its light from that fire (all but the
/// sky's share) as a share of that fire's glow, a running mean over about
/// `FIRE_PACKETS` of its own packets (a near cell catching many, over a
/// tick or two; a far one over up to `FIRE_HIST_MAX` ticks; its first
/// ticks the plain mean of those seen, `Kept`), and is drawn at that share
/// of its fire's glow now: a flare shows at once, a fire put out takes its
/// light with it, and another fire's land doesn't move. Each ring about a
/// fire (`FIRE_RING`) keeps the light it caught the same way, and where it
/// is kept long (`FIRE_RING_LONG`) its surfaces are drawn to give that
/// out: so however surfaces come and go as the flames reach out and draw
/// back, a ring is drawn at its light's own mean. A surface that now sees
/// more or less of its fire (a wall moved in the way) starts afresh, so
/// shadows come and go at once. Fires are followed from tick to tick by
/// where their glow is (within `FIRE_FOLLOW`), and a surface is known by
/// where it is from its fire's anchor, which follows the fire once it has
/// moved (`FIRE_STILL`): a torch carried keeps its light about it. A view
/// moved (more or less of a fire's glow in it) draws on as before. A world
/// drawn from an earlier tick starts afresh; the same tick drawn again
/// keeps what was kept. Only by night by a fire whose view gives the sky's
/// shares. The exposure, the middle and the night's key are metered on the
/// light as it comes, as before, but the pool the eye keys on, on the
/// light as drawn.
#[derive(Default)]
struct FireHist { tick: Option<u64>, frame: [i32; 6], fires: Vec<FireKept> }

/// One fire's light kept over ticks (`FireHist`): where its glow is (world
/// cells), the cell its surfaces are known from, its glow last drawn, by
/// surface (where it is from that cell) its share of the glow, its packets
/// a tick and how much of the fire it saw, and by ring (`FIRE_RING`) about
/// that cell its surfaces' share of the glow and their packets a tick.
#[derive(Default)]
struct FireKept { at: [f32; 3], anchor: [i32; 3], glow: f32, cells: std::collections::HashMap<[i32; 3], Kept<[f32; 3]>>, rings: std::collections::HashMap<i32, Kept<f32>> }

/// A running mean kept over ticks (`FireHist`): the mean, the packets a
/// tick it is kept over, how much of its fire its surface saw (for a
/// ring, what its surfaces kept, all told, when last drawn), and the
/// weight it holds (from 0 when new to 1 once kept long: so its first
/// ticks are the plain mean of those seen, no one tick's packets kept
/// long).
#[derive(Clone, Copy, Default)]
struct Kept<T> { mean: T, rate: f32, sees: f32, weight: f32 }

/// The packets a surface's light is averaged over (`FireHist`): its noise
/// about one part in √30, under a fifth.
const FIRE_PACKETS: f32 = 30.0;
/// The night (`look::nightness`) from which a fire's light is kept over
/// ticks, eased in to full at full night: in dusk's brighter sky its
/// packets are lost among the sky's, and it is drawn as it arrives.
const FIRE_KEPT_FROM: f32 = 0.85;
/// A packet of firelight on a cell's face, W/m² (as the sim sends it).
const FIRE_PACKET_W_M2: f32 = 1.0;
/// The longest a surface's light is averaged over, ticks (`FireHist`):
/// five seconds of play.
const FIRE_HIST_MAX: f32 = 100.0;
/// How far a fire's glow may move between ticks and still be the same
/// fire (`FireHist`), world cells: a torch carried at a run.
const FIRE_FOLLOW: f32 = 20.0;
/// How much more or less of a fire's glow a moved view must hold for
/// what is kept to be rescaled (`FireHist`): a twentieth.
const FIRE_PAN_GLOW: f32 = 0.05;
/// How long a ring's light must be kept, ticks, for its surfaces to be
/// drawn to give out its kept light (`FireHist`): half a second.
const FIRE_RING_LONG: f32 = 10.0;
/// The most a ring's surfaces are drawn brighter than they keep, to give
/// out the ring's kept light (`FireHist`).
const FIRE_RING_MAX: f32 = 4.0;
/// How far a fire's glow may wander as it flickers, the fire standing
/// still (`FireHist`), world cells.
const FIRE_STILL: f32 = 2.0;

impl FireHist {
    fn clear(&mut self) { self.tick = None; self.fires.clear() }

    /// The light on `cells` (as drawn, its fire's pools in it), its fire's
    /// part (all but `sky` of it) kept over ticks where `near` gives the
    /// fire that pools it (`fires.fires`) and how much of it the cell sees.
    fn steady(&mut self, view: &View, fires: &FireField, cells: &[usize], light: &mut [[f32; 3]], sky: &[f32], near: &[Option<(usize, f32)>], by: f32) {
        type Map<K, V> = std::collections::HashMap<K, V>;
        let ticks = self.tick.filter(|&t| view.tick >= t).map(|t| view.tick - t);
        if ticks.is_none() { self.fires.clear() }
        let frame = [view.at[0], view.at[1], view.at[2], view.nx as i32, view.ny as i32, view.nz as i32];
        let moved = self.tick.is_some() && frame != self.frame;
        let mut was = std::mem::take(&mut self.fires);
        // Each fire now: what was kept of it, the rescale for a view moved,
        // and whether it is new.
        let mut now: Vec<(FireKept, f32, bool)> = Vec::with_capacity(fires.fires.len());
        for &(at, glow) in &fires.fires {
            // The same fire as before: the nearest within `FIRE_FOLLOW`.
            let d2 = |p: &[f32; 3]| (0..3).map(|k| (p[k] - at[k]).powi(2)).sum::<f32>();
            let old = was.iter().enumerate().filter(|(_, w)| d2(&w.at) <= FIRE_FOLLOW * FIRE_FOLLOW)
                .min_by(|a, b| d2(&a.1.at).total_cmp(&d2(&b.1.at))).map(|(j, _)| j);
            let round = at.map(|v| v.round() as i32);
            let fresh = old.is_none();
            let mut kept = old.map(|j| was.swap_remove(j)).unwrap_or(FireKept { anchor: round, ..Default::default() });
            // (Its anchor follows the fire once it has moved, and what is
            // kept, known by where it is from the anchor, with it; a fire
            // flickering where it stands keeps it, its light on the same
            // ground.)
            if (0..3).any(|k| (at[k] - kept.anchor[k] as f32).abs() > FIRE_STILL) { kept.anchor = round }
            // (A view moved holds more or less of the fire's glow, its
            // light on the ground the same: what was kept, rescaled. Only
            // for a real loss or gain, not the flames' flicker.)
            let rescale = if moved && kept.glow > 0.0 && glow > 0.0 && (kept.glow / glow - 1.0).abs() > FIRE_PAN_GLOW { kept.glow / glow } else { 1.0 };
            kept.at = at;
            kept.glow = glow;
            now.push((kept, rescale, fresh));
        }
        let a_of = |rate: f32| -> f32 {
            let tau = (FIRE_PACKETS / rate.max(1e-6)).clamp(1.0, FIRE_HIST_MAX);
            1.0 - (1.0 - 1.0 / tau).powf(ticks.unwrap_or(0).min(1000) as f32)
        };
        // (The packets a tick are counted over the longest mean, whatever
        // the light's: counted as fast, a burst would shorten the mean as it
        // came, and the light be kept darker than it is.)
        let a_rate = a_of(0.0);
        let (nx, ny) = (view.nx, view.ny);
        let pos = |i: usize| [view.at[0] + (i % nx) as i32, view.at[1] + (i / nx % ny) as i32, view.at[2] + (i / (nx * ny)) as i32];
        let ring_of = |key: &[i32; 3]| (((key[0] * key[0] + key[1] * key[1]) as f32).sqrt() / FIRE_RING) as i32;
        let mut cells_now: Vec<Map<[i32; 3], Kept<[f32; 3]>>> = (0..now.len()).map(|_| Map::new()).collect();
        // (By fire and ring: the light caught now, its packets, and its
        // surfaces; and what each surface draws, kept: where, its fire and
        // ring, and its sky's share.)
        let mut caught: Vec<Map<i32, (f32, f32, f32)>> = (0..now.len()).map(|_| Map::new()).collect();
        let mut drawn: Vec<(usize, usize, i32, f32, [f32; 3])> = Vec::new();
        for (k, (&i, l)) in cells.iter().zip(light.iter()).enumerate() {
            let Some((f, sees)) = near.get(k).copied().flatten() else { continue };
            let Some((kept, rescale, _)) = now.get(f) else { continue };
            let glow = kept.glow;
            if glow <= 0.0 { continue }
            let q = sky[k].clamp(0.0, 1.0);
            let share = l.map(|v| v * (1.0 - q) / glow);
            let rate = l.iter().sum::<f32>() * (1.0 - q) / FIRE_PACKET_W_M2;
            let p = pos(i);
            let key: [i32; 3] = std::array::from_fn(|b| p[b] - kept.anchor[b]);
            let found = kept.cells.get(&key).copied();
            // (A surface new, or seeing more or less of its fire, starts
            // afresh.)
            let mut e = found.filter(|o| (o.sees - sees).abs() < 0.01).map(|o| Kept { mean: o.mean.map(|v| v * rescale), ..o }).unwrap_or(Kept { mean: share, rate, sees, weight: 0.0 });
            let a = a_of(e.rate);
            e.weight += a * (1.0 - e.weight);
            let gain = (a / e.weight.max(1e-6)).min(1.0);
            for b in 0..3 { e.mean[b] += gain * (share[b] - e.mean[b]) }
            e.rate += a_rate * (rate - e.rate);
            let ring = ring_of(&key);
            let c = caught[f].entry(ring).or_default();
            c.0 += share.iter().sum::<f32>();
            c.1 += rate;
            c.2 += 1.0;
            drawn.push((k, f, ring, q, e.mean));
            cells_now[f].insert(key, e);
        }
        // Each ring round a fire keeps the light it caught, as a running
        // mean like its surfaces' (over its surfaces' packets), and its
        // surfaces are drawn to give that out: so however surfaces come
        // and go (the flames reaching out and drawing back, each surface
        // starting from what it catches as it comes, the most when it
        // comes), a ring is drawn as bright as its light's own mean. A ring
        // new starts from what it catches now, as does each ring of a fire
        // new or of a view moved as the ticks go on; a ring none of whose
        // surfaces it pools now is let go.
        let mut sums: Vec<Map<i32, f32>> = (0..now.len()).map(|_| Map::new()).collect();
        for &(_, f, ring, _, e) in &drawn { *sums[f].entry(ring).or_default() += e.iter().sum::<f32>() }
        let mut scale: Vec<Map<i32, f32>> = (0..now.len()).map(|_| Map::new()).collect();
        for (f, (kept, _, fresh)) in now.iter_mut().enumerate() {
            let mut rings = Map::new();
            for (&ring, &(sum, rate, n)) in &caught[f] {
                let old = kept.rings.get(&ring).copied();
                // (A view moved holds more or less of the ring. Drawn again
                // at the same tick (a pan, paused): what it kept, scaled by
                // how much more or less its surfaces in view keep now, so it
                // neither jumps nor takes one tick's packets. Moved as the
                // ticks go on: it starts again from what it catches, as
                // the fire's light may have spread or drawn in since.)
                let held = sums[f].get(&ring).copied().unwrap_or(0.0);
                let mut r = match old {
                    Some(o) if !*fresh && moved && ticks == Some(0) && o.sees > 0.0 && held > 0.0 => Kept { mean: o.mean * held / o.sees, ..o },
                    Some(o) if !*fresh && !moved => o,
                    _ => Kept { mean: sum, rate: rate / n, sees: 0.0, weight: 0.0 },
                };
                let a = a_of(r.rate);
                r.weight += a * (1.0 - r.weight);
                r.mean += (a / r.weight.max(1e-6)).min(1.0) * (sum - r.mean);
                r.rate += a_rate * (rate / n - r.rate);
                r.sees = held;
                rings.insert(ring, r);
            }
            // (Only where the light is kept long: near the fire, its
            // surfaces catch packets enough to follow it within a few
            // ticks, and are drawn as they keep it.)
            for (&ring, &total) in &sums[f] {
                let Some(&Kept { mean, rate, .. }) = rings.get(&ring) else { continue };
                if FIRE_PACKETS / rate.max(1e-6) <= FIRE_RING_LONG { continue }
                scale[f].insert(ring, if total > 0.0 { (mean / total).min(FIRE_RING_MAX) } else { 0.0 });
            }
            kept.rings = rings;
        }
        for &(k, f, ring, q, e) in &drawn {
            let g = now[f].0.glow * scale[f].get(&ring).copied().unwrap_or(1.0);
            let l = &mut light[k];
            *l = std::array::from_fn(|b| l[b] * (1.0 - by) + (l[b] * q + e[b] * g) * by);
        }
        self.fires = now.into_iter().zip(cells_now).map(|((mut k, _, _), c)| { k.cells = c; k }).collect();
        self.tick = Some(view.tick);
        self.frame = frame;
    }
}

/// Where a fire's light reaches: for each column (x fastest), the nearest
/// column holding a glowing cell (a burning log, a flame) and how far it is
/// (cells), and each such column's light's height (the middle of its
/// glowing cells, view cells). None if nothing glows. Glowing columns
/// within `FIRE_JOIN` of each other are one fire (`fires`: where its glow
/// is, world cells, and how much, W, all the glow nearest it; `fire_of`: by glowing column, which).
struct FireField { dist: Vec<f32>, src: Vec<u32>, src_z: Vec<f32>, lights: Vec<([f32; 3], [f32; 3])>, fire_of: Vec<u32>, fires: Vec<([f32; 3], f32)> }

/// Glowing columns this near each other (cells, across or along) are one
/// fire (`FireField::fires`): a camp's logs and flames, not the next camp.
const FIRE_JOIN: isize = 5;

impl FireField {
    /// How far within the fire's reach column `col` is: 1 to `FIRE_FULL`,
    /// easing to 0 at `FIRE_REACH`.
    fn weight(&self, col: usize) -> f32 {
        let t = ((self.dist[col] - FIRE_FULL) / (FIRE_REACH as f32 - FIRE_FULL)).clamp(0.0, 1.0);
        1.0 - t * t * (3.0 - 2.0 * t)
    }
}

fn fire_field(view: &View) -> Option<FireField> {
    let (nx, ny) = (view.nx, view.ny);
    let plane = nx * ny;
    let (mut zsum, mut zn, mut glow) = (vec![0.0f32; plane], vec![0u32; plane], vec![[0.0f32; 3]; plane]);
    for (i, c) in view.cells.iter().enumerate() {
        if c.glow.iter().sum::<f32>() > SELF_LIT_W {
            zsum[i % plane] += (i / plane) as f32 + 0.5;
            zn[i % plane] += 1;
            for b in 0..3 { glow[i % plane][b] += c.glow[b] }
        }
    }
    if !zn.iter().any(|&n| n > 0) { return None }
    let src_z: Vec<f32> = zsum.iter().zip(&zn).map(|(s, &n)| if n > 0 { s / n as f32 } else { 0.0 }).collect();
    // Each glowing column as one light (world cells), for the figures.
    let lights = (0..plane).filter(|&c| zn[c] > 0).map(|c| ([(c % nx) as f32 + 0.5 + view.at[0] as f32, (c / nx) as f32 + 0.5 + view.at[1] as f32, src_z[c] + view.at[2] as f32], glow[c])).collect();
    // The nearest glowing column, passed on from neighbour to neighbour in
    // two sweeps (exact enough for a fade).
    let mut src: Vec<u32> = (0..plane).map(|c| if zn[c] > 0 { c as u32 } else { u32::MAX }).collect();
    let d2 = |c: usize, s: u32| { let (dx, dy) = ((c % nx) as f32 - (s as usize % nx) as f32, (c / nx) as f32 - (s as usize / nx) as f32); dx * dx + dy * dy };
    let mut dist: Vec<f32> = (0..plane).map(|c| if zn[c] > 0 { 0.0 } else { f32::MAX }).collect();
    for pass in 0..2 {
        let order: Box<dyn Iterator<Item = usize>> = if pass == 0 { Box::new(0..plane) } else { Box::new((0..plane).rev()) };
        let steps: [(isize, isize); 4] = if pass == 0 { [(-1, 0), (0, -1), (-1, -1), (1, -1)] } else { [(1, 0), (0, 1), (1, 1), (-1, 1)] };
        for c in order {
            let (x, y) = ((c % nx) as isize, (c / nx) as isize);
            for (dx, dy) in steps {
                let (a, b) = (x + dx, y + dy);
                if a < 0 || b < 0 || a >= nx as isize || b >= ny as isize { continue }
                let s = src[b as usize * nx + a as usize];
                if s == u32::MAX { continue }
                let d = d2(c, s);
                if d < dist[c] { dist[c] = d; src[c] = s }
            }
        }
    }
    // Fires: glowing columns joined to any within `FIRE_JOIN`.
    let mut parent: Vec<u32> = (0..plane as u32).collect();
    fn root(p: &mut [u32], mut a: u32) -> u32 { while p[a as usize] != a { p[a as usize] = p[p[a as usize] as usize]; a = p[a as usize] } a }
    for c in (0..plane).filter(|&c| zn[c] > 0) {
        let (x, y) = ((c % nx) as isize, (c / nx) as isize);
        for b in (y - FIRE_JOIN).max(0)..=(y + FIRE_JOIN).min(ny as isize - 1) { for a in (x - FIRE_JOIN).max(0)..=(x + FIRE_JOIN).min(nx as isize - 1) {
            let d = b as usize * nx + a as usize;
            if d < c && zn[d] > 0 { let (ra, rb) = (root(&mut parent, c as u32), root(&mut parent, d as u32)); parent[ra as usize] = rb }
        }}
    }
    let mut fire_of = vec![u32::MAX; plane];
    let mut fires: Vec<([f32; 3], f32)> = Vec::new();
    let mut id = std::collections::HashMap::new();
    for c in (0..plane).filter(|&c| zn[c] > 0) {
        let r = root(&mut parent, c as u32);
        let f = *id.entry(r).or_insert_with(|| { fires.push(([0.0; 3], 0.0)); fires.len() as u32 - 1 });
        fire_of[c] = f;
        let g: f32 = glow[c].iter().sum();
        let at = [(c % nx) as f32 + 0.5 + view.at[0] as f32, (c / nx) as f32 + 0.5 + view.at[1] as f32, src_z[c] + view.at[2] as f32];
        let e = &mut fires[f as usize];
        for k in 0..3 { e.0[k] += at[k] * g }
        e.1 += g;
    }
    for f in &mut fires { if f.1 > 0.0 { f.0 = f.0.map(|v| v / f.1) } }
    // (Its glow, all of it: embers below `SELF_LIT_W` light the land too,
    // each counted to the fire of its nearest glowing column.)
    for f in &mut fires { f.1 = 0.0 }
    for (i, c) in view.cells.iter().enumerate() {
        let g: f32 = c.glow.iter().sum();
        if g <= 0.0 { continue }
        let s = src[i % plane];
        if s == u32::MAX { continue }
        if let Some(&f) = fire_of.get(s as usize) { if f != u32::MAX { fires[f as usize].1 += g } }
    }
    Some(FireField { dist: dist.into_iter().map(|d| d.sqrt()).collect(), src, src_z, lights, fire_of, fires })
}

/// By night, near a fire (`FireField::weight`), its light arrives as
/// sparse packets (most cells none in a tick, a few many times the floor):
/// `despeckle` clamping them threw away nearly all of it, and the few it
/// let through showed as warm blotches. So there the sim's own light
/// (`sim_light`, before despeckling) of every cell beyond the fire's
/// middle (`FIRE_CORE`), and of any dimmer than `FIRE_POOL_BELOW` floors
/// within it, is pooled by distance from the fire (rings `FIRE_RING`
/// cells wide) and given back to those cells as the sim's own profile of
/// distance (eased over a few rings, never rising away from the fire past
/// its middle; all that was pooled given out), to each cell by how much
/// of the fire it sees in a straight line: the ground shows what the
/// sim's light averages at that distance, falling off as steeply as it
/// does, shadowed by what stands in the way. Brighter cells in the middle
/// keep their light and give only what `despeckle` clamped off them
/// (`lone`). Pools are kept apart by whether a cell is under a roof and
/// whether it is a top or a side (and by kind, `by_kind`), so light
/// doesn't move from walls to the floor or under a roof; a pool whose
/// light reaches none of its cells keeps what it had. All of it fades out
/// with the weight. Gives the light with what was moved taken off, and
/// what to add back once it is smoothed.
fn keep_firelight(view: &View, cells: &[usize], mut values: Vec<[f32; 3]>, sim_light: Option<&[[f32; 3]]>, lone: Vec<[f32; 3]>, fires: Option<&FireField>, floor: f32, by_kind: bool) -> (Vec<[f32; 3]>, Option<Pooled>) {
    let (Some(fires), Some(sim_light)) = (fires, sim_light) else { return (values, None) };
    let (nx, ny) = (view.nx, view.ny);
    let plane = nx * ny;
    let roofs = roofs(view);
    let rings = (FIRE_REACH as f32 / FIRE_RING) as usize + 1;
    // The pools: by fire (the nearest: one fire's light isn't given to
    // land by another), ring, roofed or not, top or side, and kind.
    let fire_pools = rings * 16;
    let fire_of = |col: usize| fires.fire_of.get(fires.src[col] as usize).copied().unwrap_or(0) as usize;
    let pool_of = |i: usize, col: usize| -> usize {
        let covered = roofs[col] > i / plane + 1;
        let top = i + plane >= view.cells.len() || view.cells[i + plane].kind != SOLID;
        let kind = if by_kind { view.cells[i].kind.min(3) as usize } else { 0 };
        let ring = ((fires.dist[col] / FIRE_RING) as usize).min(rings - 1);
        fire_of(col) * fire_pools + ((kind * 2 + covered as usize) * 2 + top as usize) * rings + ring
    };
    let pools = fire_pools * fires.fires.len().max(1);
    let (mut energy, mut weight) = (vec![[0.0f32; 3]; pools], vec![0.0f32; pools]);
    // (where in `cells`, the cell, its class, its ring position, how much
    // the fire sees it, what was moved off it, the sky's light on it,
    // whether it is pooled: not the fire's middle)
    let mut near: Vec<(usize, usize, usize, f32, f32, [f32; 3], f32, bool)> = Vec::new();
    // (And by each: its fire, and how much of it it sees.)
    let mut seen_by: Vec<(usize, f32)> = Vec::new();
    // Only the fire's light is pooled: the sky's (at dusk most of the
    // light, by moonlight some) stays on each cell, else what the fire
    // can't see would give its skylight to what it can. The sky's light on
    // a cell is its own share of the steady light (`ViewCell::sky`) where
    // the view says (a valley's 10 cm cells: shade and all, as traced
    // there); elsewhere (and where none of its light is the sky's) its
    // class's dimmest ring beyond the fire's middle, ring by ring a mean
    // over enough cells to be steady.
    let (mut ring_sum, mut ring_n) = (vec![[0.0f32; 3]; pools], vec![0usize; pools]);
    for (k, &i) in cells.iter().enumerate() {
        let col = i % plane;
        if fires.weight(col) <= 0.0 || roofs[col] > i / plane + 1 { continue }
        let pool = pool_of(i, col);
        for b in 0..3 { ring_sum[pool][b] += values[k][b] }
        ring_n[pool] += 1;
    }
    let core = (FIRE_CORE / FIRE_RING) as usize;
    let sky: Vec<[f32; 3]> = (0..pools).step_by(rings).map(|class| {
        (class + core..class + rings).filter(|&p| ring_n[p] >= SKY_RING_CELLS).map(|p| ring_sum[p].map(|v| v / ring_n[p] as f32))
            .min_by(|a, b| a.iter().sum::<f32>().total_cmp(&b.iter().sum::<f32>())).unwrap_or([0.0; 3])
    }).collect();
    for (k, &i) in cells.iter().enumerate() {
        let col = i % plane;
        let w = fires.weight(col);
        // Under a roof the fire's light is what came round, drawn as the
        // sim gives it (despeckled), as before: nothing moves there.
        if w <= 0.0 || roofs[col] > i / plane + 1 { continue }
        let dim = fires.dist[col] > FIRE_CORE || values[k].iter().sum::<f32>() <= floor * FIRE_POOL_BELOW;
        let pool = pool_of(i, col);
        // (The share is of the sim's light, before `despeckle` clamped it.)
        let base = if view.cells[i].sky > 0.0 { std::array::from_fn(|b| values[k][b].min(sim_light[k][b] * view.cells[i].sky)) } else { sky[pool / rings] };
        let lit = fire_sees(view, fires, i);
        // A pooled cell the fire sees gives its share of the sim's own
        // light, before `despeckle` clamped it (what it clamped is the
        // fire's light there, and pooling smooths it as well), and takes
        // its share back. One it doesn't see (behind a wall) gets only
        // light come round by other ways, sparse packets like any stray:
        // it gives its light as despeckled, and what was clamped off it,
        // as a brighter one (the fire's middle) does, which keeps its
        // light.
        let moved: [f32; 3] = if dim { std::array::from_fn(|b| (values[k][b] - base[b]).max(0.0) * w) } else { [0.0; 3] };
        for b in 0..3 { values[k][b] -= moved[b] }
        // (What despeckling clamped off it, the sim's light above the
        // drawn, is the fire's: given as well, as before.)
        let given: [f32; 3] = if dim && lit > 0.0 { std::array::from_fn(|b| moved[b] + (sim_light[k][b] - values[k][b] - moved[b]).max(0.0) * w) } else { std::array::from_fn(|b| moved[b] + lone[k][b] * w) };
        for b in 0..3 { energy[pool][b] += given[b] }
        if dim { weight[pool] += lit }
        near.push((k, i, pool - pool % rings, fires.dist[col] / FIRE_RING - 0.5, if dim { lit } else { 0.0 }, moved, base.iter().sum::<f32>(), dim));
        seen_by.push((fire_of(col), lit));
    }
    if energy.iter().all(|e| *e == [0.0; 3]) { return (values, None) }
    // Each class's light by distance: the energy and the cells it reaches,
    // ring by ring, eased over a few rings (a Gaussian, σ 1.5 rings), never
    // rising away from the fire, and scaled so the class gives out what was
    // pooled in it; each cell takes it at its own distance (between ring
    // middles), so the pool is a gradient, not rings.
    let kernel: Vec<f32> = (-4i32..=4).map(|d| (-(d * d) as f32 / (2.0 * 1.5 * 1.5)).exp()).collect();
    let mut profile = vec![[0.0f32; 3]; pools];
    for class in (0..pools).step_by(rings) {
        let total: f32 = energy[class..class + rings].iter().map(|e| e.iter().sum::<f32>()).sum();
        if total <= 0.0 { continue }
        let mut last = f32::MAX;
        // (The fire's middle, mostly kept as it is, sets no limit.)
        for r in 0..rings {
            let (mut e, mut w) = ([0.0f32; 3], 0.0f32);
            for (d, k) in (-4i32..=4).zip(&kernel) {
                let q = r as i32 + d;
                if q < 0 || q >= rings as i32 { continue }
                for b in 0..3 { e[b] += energy[class + q as usize][b] * k }
                w += weight[class + q as usize] * k;
            }
            // (A ring with no cell to take light near it takes none and
            // sets no limit on the rings beyond.)
            if w <= 0.0 { continue }
            let m = e.map(|v| v / w);
            let sum: f32 = m.iter().sum();
            let m = if sum > last { m.map(|v| v * last / sum) } else { m };
            if r >= core { last = last.min(sum) }
            profile[class + r] = m;
        }
    }
    let at_r = |class: usize, r: f32| -> [f32; 3] {
        let r = r.clamp(0.0, (rings - 1) as f32);
        let (a, t) = (r.floor() as usize, r.fract());
        let b = (a + 1).min(rings - 1);
        std::array::from_fn(|k| profile[class + a][k] * (1.0 - t) + profile[class + b][k] * t)
    };
    let mut given = vec![0.0f32; pools];
    for &(_, _, class, r, lit, _, _, _) in &near { given[class] += lit * at_r(class, r).iter().sum::<f32>() }
    let mut out = Pooled { seen_by, at: Vec::with_capacity(near.len()), cells: Vec::with_capacity(near.len()), add: Vec::with_capacity(near.len()), moved: Vec::with_capacity(near.len()), fire_lit: Vec::with_capacity(near.len()), sky: Vec::with_capacity(near.len()) };
    for (k, i, class, r, lit, moved, base, dim) in near {
        let total: f32 = energy[class..class + rings].iter().map(|e| e.iter().sum::<f32>()).sum();
        out.at.push(k);
        out.cells.push(i);
        // A class the fire's light reaches nowhere keeps what it had.
        let add = if given[class] > 0.0 { at_r(class, r).map(|v| v * lit * total / given[class]) } else { moved };
        out.add.push(add);
        out.moved.push(moved);
        // Lit by the fire more than by the sky: the fire's light given it
        // beyond the sky's kept on it (the fire's middle: its own light).
        let fire: f32 = if dim { add.iter().sum() } else { values[k].iter().sum::<f32>() - base };
        out.fire_lit.push(fire > base);
        // (And the share of its light that is the sky's.)
        out.sky.push(if base + fire.max(0.0) > 0.0 { base / (base + fire.max(0.0)) } else { 1.0 });
    }
    (values, Some(out))
}

/// How much of the fire's light can reach cell `i` (view cells) in a
/// straight line (0 … 1): rays from the nearest glowing column at three
/// heights (its glow, and the flames 0.4 and 0.8 m above it), to the cell's
/// open face; what is within `FIRE_NEAR_CLEAR` of the fire (its own logs
/// and stones, lower than the flames 0.4 m up: a wall as close stands in
/// the way), a glowing cell and the cell itself don't block. Each ray is
/// walked on its own: an overhang (an eave, a lintel) can hide the flames'
/// top from ground that still sees the glow below.
fn fire_sees(view: &View, fires: &FireField, i: usize) -> f32 {
    let (nx, ny, nz) = (view.nx, view.ny, view.nz);
    let plane = nx * ny;
    let s = fires.src[i % plane] as usize;
    let top = i + plane >= view.cells.len() || view.cells[i + plane].kind != SOLID;
    let to = [(i % nx) as f32 + 0.5, (i / nx % ny) as f32 + 0.5, (i / plane) as f32 + if top { 1.05 } else { 0.5 }];
    let base = [(s % nx) as f32 + 0.5, (s / nx) as f32 + 0.5, fires.src_z[s]];
    let blocks = |j: usize| view.cells[j].kind == SOLID && view.cells[j].glow.iter().sum::<f32>() <= SELF_LIT_W;
    let low = (base[2] + 4.0) as usize;
    let clear = |from: [f32; 3]| {
        let len = ((to[0] - from[0]).powi(2) + (to[1] - from[1]).powi(2) + (to[2] - from[2]).powi(2)).sqrt();
        let n = len.ceil() as usize;
        (1..n).all(|step| {
            let t = step as f32 / n as f32;
            let p: [f32; 3] = std::array::from_fn(|k| from[k] + (to[k] - from[k]) * t);
            if p[2] < 0.0 || p[2] >= nz as f32 { return true }
            let col = p[1] as usize * nx + p[0] as usize;
            if len * t < FIRE_NEAR_CLEAR && !(low < nz && blocks(low * plane + col)) { return true }
            let j = p[2] as usize * plane + col;
            j == i || !blocks(j)
        })
    };
    [8.0, 4.0, 0.0].into_iter().filter(|up| clear([base[0], base[1], (base[2] + up).min(nz as f32 - 0.5)])).count() as f32 / 3.0
}

/// What `keep_firelight` took and gives back, by cell near a fire: where in
/// the surface cells, which cell, the ring's share it gets (added after the
/// light is smoothed: it is smooth already, and so doesn't bleed past a
/// roof's edge), what was moved off it, and whether the fire lights it more
/// than the sky does.
struct Pooled { seen_by: Vec<(usize, f32)>, at: Vec<usize>, cells: Vec<usize>, add: Vec<[f32; 3]>, moved: Vec<[f32; 3]>, fire_lit: Vec<bool>, sky: Vec<f32> }

/// Smooth light in two parts: its brightness over a small neighbourhood (so
/// shadow edges stay sharp), its colour over a wider one. Dim corners get only
/// the odd packet, each of one colour, so their colour is the noisiest part.
fn smooth_colour(view: &View, cells: &[usize], raw: Vec<[f32; 3]>, by_kind: bool) -> Vec<[f32; 3]> {
    let near = smooth(view, cells, raw.clone(), SMOOTH_PASSES, by_kind);
    let wide = smooth(view, cells, raw, COLOUR_SMOOTH_PASSES, by_kind);
    near.iter().zip(&wide).map(|(n, w)| {
        let (bright, wsum) = (n.iter().sum::<f32>(), w.iter().sum::<f32>());
        if wsum <= 0.0 { return *n }
        w.map(|v| v / wsum * bright)
    }).collect()
}

/// Average a per-cell light over each listed cell and those of its 26
/// neighbours that are also listed (the cell itself counts twice), `passes`
/// times over; `by_kind`: only those of its own kind (a tuft's light isn't
/// the soil's under it). `values[k]` belongs to `cells[k]`.
fn smooth(view: &View, cells: &[usize], mut values: Vec<[f32; 3]>, passes: usize, by_kind: bool) -> Vec<[f32; 3]> {
    let (nx, ny, nz) = (view.nx as isize, view.ny as isize, view.nz as isize);
    // Where each listed cell's value sits in `values`.
    let mut slot = vec![u32::MAX; view.cells.len()];
    for (k, &i) in cells.iter().enumerate() { slot[i] = k as u32 }
    for _ in 0..passes {
        values = cells.iter().enumerate().map(|(k, &i)| {
            let (x, y, z) = (i as isize % nx, i as isize / nx % ny, i as isize / (nx * ny));
            let mut sum = values[k].map(|v| v * 2.0);
            let mut n = 2.0f32;
            for dz in -1..=1 { for dy in -1..=1 { for dx in -1..=1 {
                let (a, b, c) = (x + dx, y + dy, z + dz);
                if (dx, dy, dz) == (0, 0, 0) || a < 0 || b < 0 || c < 0 || a >= nx || b >= ny || c >= nz { continue }
                let j = ((c * ny + b) * nx + a) as usize;
                let s = slot[j];
                if s == u32::MAX || (by_kind && view.cells[j].kind != view.cells[i].kind) { continue }
                for band in 0..3 { sum[band] += values[s as usize][band] }
                n += 1.0;
            }}}
            sum.map(|v| v / n)
        }).collect();
    }
    values
}

/// Each listed cell's glow (W per band) in the simulation's own colour:
/// its band split averaged with its glowing neighbours' (packets are one
/// band each, so a single cell's split is noisy; the average is the same
/// physics, Planck's law and soot's spectrum through the bands), its total
/// its own. A view-only smoothing, like the light's.
fn glow_split(view: &View, cells: &[usize]) -> Vec<[f32; 3]> {
    let own: Vec<[f32; 3]> = cells.iter().map(|&i| view.cells[i].glow).collect();
    if own.iter().all(|g| g.iter().sum::<f32>() <= 0.0) { return own }
    let near = smooth(view, cells, own.clone(), GLOW_SMOOTH_PASSES, false);
    own.iter().zip(&near).map(|(g, n)| {
        let (total, sum) = (g.iter().sum::<f32>(), n.iter().sum::<f32>());
        if total <= 0.0 || sum <= 0.0 { *g } else { n.map(|v| v / sum * total) }
    }).collect()
}

/// Optical depth of the gas in one cell, as drawn.
fn gas_tau(c: &ViewCell) -> f32 { c.soot * SOOT_TAU + c.mist * MIST_TAU }
/// The same, as the simulation's light sees it (see fv-core `rad.rs`):
/// soot 1 m⁻¹ and drops 0.15 m⁻¹ per mg/L, over a 0.1 m cell.
fn gas_tau_sim(c: &ViewCell) -> f32 { c.soot * 0.1 + c.mist * 0.015 }

/// Smoke and flame sprites for the gas in one cell, if there's enough to see.
fn gas_sprites(c: &ViewCell, xyz: [i32; 3], light: [f32; 3], f: &mut Frame) {
    let (soot, mist) = (c.soot * SOOT_TAU, c.mist * MIST_TAU);
    let tau = soot + mist;
    if tau > SMOKE_MIN_TAU {
        // Mixed smoke: its colour is the soot and mist albedos weighted by how
        // much each blocks the light.
        let a = (soot * SOOT_ALBEDO + mist * MIST_ALBEDO) / tau;
        f.smoke.push(Sprite {
            cell: [xyz[0], xyz[1], xyz[2], 0],
            albedo: [a, a, a, tau],
            light: [light[0], light[1], light[2], 0.0],
            glow: [0.0; 4],
            mirror: [0.0; 4],
            living: [0; 4],
        });
    }
    let total: f32 = c.glow.iter().sum();
    if total > FLAME_MIN_W {
        let g = c.glow.map(|w| w * FLAME_W_TO_W_M2);
        f.flames.push(Sprite { cell: [xyz[0], xyz[1], xyz[2], 0], albedo: [0.0; 4], light: [0.0; 4], glow: [g[0], g[1], g[2], total], mirror: [0.0; 4], living: [0; 4] });
    }
}


/// What a water surface on top of cell `at` mirrors toward the camera: the
/// camera looks down at atan(½) from +x, +y, so the mirrored ray leaves the
/// surface rising at atan(½) toward −x, −y. Followed through the grid, it
/// either meets a solid (whose lit colour it shows) or leaves the box (the
/// sky's), and whether it is the sky (1) or not (0).
fn mirrored(view: &View, colours: &[[f32; 3]], at: [usize; 3], sky: [f32; 3]) -> ([f32; 3], f32) {
    let (nx, ny, nz) = (view.nx as f32, view.ny as f32, view.nz as f32);
    let d = [-0.632_f32, -0.632, 0.447]; // (−1, −1, ½·√2) normalised
    let mut p = [at[0] as f32 + 0.5, at[1] as f32 + 0.5, at[2] as f32 + 1.01];
    for _ in 0..400 {
        for k in 0..3 { p[k] += d[k] * 0.25 }
        if p[0] < 0.0 || p[1] < 0.0 || p[0] >= nx || p[1] >= ny || p[2] >= nz { return (sky, 1.0) }
        let c = &view.cells[((p[2] as usize) * view.ny + p[1] as usize) * view.nx + p[0] as usize];
        if c.kind == SOLID {
            let col = colours.get(c.substance as usize).copied().unwrap_or([0.0; 3]);
            return (std::array::from_fn(|k| col[k] * c.light[k]), 0.0);
        }
    }
    (sky, 1.0)
}

/// Sprites for standing water `water_mm` deep over the bed cell `bed`
/// (whose dry colour is `bed_albedo`, lit by `light`), `rise` ≥ 1 cells
/// deep as drawn: the surface's top face at the water's level, and the
/// water's sides where nothing stands in front of them (the box's cut
/// edge). View only.
#[allow(clippy::too_many_arguments)]
fn water_column(view: &View, colours: &[[f32; 3]], bed: [usize; 3], rise: usize, water_mm: f32, bed_albedo: [f32; 3], light: [f32; 3], sky: [f32; 3], whole: bool, sky_share: f32, out: &mut Vec<Sprite>) {
    let (nx, ny, nz) = (view.nx, view.ny, view.nz);
    let idx = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    let [x, y, zb] = bed;
    // The surface: `rise` cells up, but never into a solid above (an
    // overhang), whatever depth the view reports.
    let top = (zb + 1..=(zb + rise).min(nz - 1)).take_while(|&z| view.cells[idx(x, y, z)].kind != SOLID).last().unwrap_or(zb);
    if top == zb { return }
    // The bed as seen through the water: darkened and tinted by the water
    // (`wet_surface`), and how much of it shows through the murk.
    let (seen, _) = wet_surface(bed_albedo, water_mm);
    let cos_t = (1.0 - (VIEW_INCIDENCE.sin() / WATER_N).powi(2)).sqrt();
    let path_m = water_mm / 1_000.0 * (1.0 / cos_t + 2.0);
    let shows = (-POND_TURBIDITY_PER_M * path_m).exp();
    let body: [f32; 3] = std::array::from_fn(|k| POND_DEEP[k] + (POND_SHALLOW[k] - POND_DEEP[k]) * shows.sqrt());
    // Is this neighbour of a water cell open, so the water's side shows?
    // Only at the cut edge of a whole box, or beside air with no water.
    let open_side = |a: usize, b: usize, z: usize| {
        if a >= nx || b >= ny { return whole }
        let c = &view.cells[idx(a, b, z)];
        // A solid drawn smaller (`shrinks`) no longer hides the water's side.
        let above = (z + 1 < nz).then(|| view.cells[idx(a, b, z + 1)].kind);
        (c.kind != SOLID || shrinks(c, above)) && c.water_mm <= 0.0
    };
    let at = view.at;
    for z in zb + 1..=top {
        let surface = z == top;
        let sides = [open_side(x + 1, y, z), open_side(x, y + 1, z)];
        if !surface && sides == [false; 2] { continue }
        let mut flags = WATER | ((top - z).min(7) as i32) << WATER_DEPTH_SHIFT;
        if sides[0] { flags |= OPEN_X }
        if sides[1] { flags |= OPEN_Y }
        let (mut mirror, mut open_sky) = ([0.0f32; 4], 0.0);
        if surface {
            flags |= OPEN_Z | WET;
            // The far shore: the bank rising behind the water (−x, −y).
            let bank = |a: usize, b: usize| { let c = &view.cells[idx(a, b, z)]; c.kind == SOLID || c.water_mm <= 0.0 };
            if x > 0 && bank(x - 1, y) { flags |= WET_RIM_X }
            if y > 0 && bank(x, y - 1) { flags |= WET_RIM_Y }
            // What it mirrors: the sky low down (atan ½ up, brighter than
            // the dome's average that `sky` is), or a bank in the way.
            let (m, seen) = mirrored(view, colours, [x, y, z], sky.map(|v| v * HORIZON_SKY));
            mirror = [m[0], m[1], m[2], fresnel(VIEW_INCIDENCE)];
            open_sky = seen;
        }
        out.push(Sprite {
            cell: [x as i32 + at[0], y as i32 + at[1], z as i32 + at[2], flags],
            albedo: [body[0], body[1], body[2], 1.0],
            // (w: 1 where the surface mirrors the sky, not a bank.)
            light: [light[0], light[1], light[2], with_sky_share(open_sky, sky_share)],
            glow: [seen[0], seen[1], seen[2], if surface { shows } else { 0.0 }],
            mirror,
            living: [0; 4],
        });
    }
}

/// Fresnel reflectance of a water surface for unpolarised light arriving
/// `theta` from its normal (radians).
fn fresnel(theta: f32) -> f32 {
    let (ci, si) = (theta.cos(), theta.sin());
    let st = si / WATER_N;
    let ct = (1.0 - st * st).max(0.0).sqrt();
    let rs = ((ci - WATER_N * ct) / (ci + WATER_N * ct)).powi(2);
    let rp = ((ct - WATER_N * ci) / (ct + WATER_N * ci)).powi(2);
    (rs + rp) / 2.0
}

/// How a surface looks under open water `depth_mm` deep: its colour (linear,
/// what's seen through the water) and the water's own reflectance toward
/// the camera.
///
/// - Wet things look darker: light that has come up from the bed is partly
///   reflected back down at the water's underside (about half, by total
///   internal reflection) and the bed absorbs some of it again (Lekner &
///   Dorf 1988, Appl. Opt. 27, 1278): a_wet = (1 − R)(1 − r̄)·a / (1 − r̄·a),
///   r̄ = 1 − (1 − r̄_out)/n² the water's internal reflectance, from its
///   hemispherical external reflectance r̄_out ≈ 0.066.
/// - The water tints what's under it by its own absorption per band
///   (fv-core's `WATER_KAPPA_MILLI_PER_M`, Pope & Fry 1997) over the path
///   down (refracted) and back up (diffuse, about twice the depth): blue-green
///   in deep water, nothing to see in a puddle.
/// - The surface mirrors the sky by Fresnel's law at the camera's angle.
fn wet_surface(dry: [f32; 3], depth_mm: f32) -> ([f32; 3], f32) {
    let r = fresnel(VIEW_INCIDENCE);
    let r_internal = 1.0 - (1.0 - 0.066) / (WATER_N * WATER_N);
    let cos_t = (1.0 - (VIEW_INCIDENCE.sin() / WATER_N).powi(2)).sqrt();
    let path_m = depth_mm / 1_000.0 * (1.0 / cos_t + 2.0);
    // Visible bands [red, green, blue] of fv-core's table (per metre).
    let kappa = [1, 2, 3].map(|b| fv_core::substance::WATER_KAPPA_MILLI_PER_M[b] as f32 / 1_000.0);
    let film = (depth_mm / WET_FILM_MM).clamp(0.0, 1.0);
    let colour = std::array::from_fn(|k| {
        let a = dry[k] * (-kappa[k] * path_m).exp();
        let wet = (1.0 - r) * (1.0 - r_internal) * a / (1.0 - r_internal * a);
        dry[k] + (wet - dry[k]) * film
    });
    (colour, r * film)
}

/// A sprite's `albedo.w`: how much of the cell is there to draw, 0 … 1.
/// A solid: what's left of it (`left`: it shrinks as it burns). A tuft
/// (grass, leaves, twigs): as full as its solid against a full cell's
/// (`sparse`), so a bare winter crown of twigs (a twentieth of a full
/// cell) draws as a see-through dither, burning or not; its colour greys
/// to ash only by `left` (what it held when whole), see `surface_colour`.
/// A plant cell (`plant`: a `Leafy` look) is thinned by its own fill in
/// the shader (its mass against its species' crown fill), so here only
/// by what has burnt.
fn shown_left(c: &ViewCell, plant: bool) -> f32 {
    let left = c.left as f32 / 255.0;
    if c.kind != POROUS || plant { left } else { left.min(1.0 - c.sparse as f32 / 255.0) }
}

/// A solid's colour as it is now: darkened as it chars, greying to ash as it
/// burns away (linear).
fn surface_colour(base: [f32; 3], c: &ViewCell, char_lin: [f32; 3], ash_lin: [f32; 3]) -> [f32; 3] {
    let charred = (c.char as f32 / 255.0).powf(0.7) * 0.92;
    let gone = (1.0 - c.left as f32 / 255.0).clamp(0.0, 1.0);
    // Ash shows only once most of the solid has gone, and only as much as
    // it burnt: grass or litter eaten or rotted away isn't ash (its last
    // flecks stay its own colour, not pale grey over bare winter ground).
    let ashen = ((gone - 0.6) / 0.4).clamp(0.0, 1.0) * (c.char as f32 / 255.0 * 2.0).min(1.0);
    std::array::from_fn(|k| {
        let v = base[k] + (char_lin[k] - base[k]) * charred;
        v + (ash_lin[k] - v) * ashen
    })
}

impl Grade {
    /// Desaturate and haze an sRGB colour.
    fn apply(&self, c: [u8; 3]) -> [u8; 3] {
        let c = c.map(|v| v as f32);
        let l = c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
        std::array::from_fn(|k| {
            let v = c[k] + (l - c[k]) * self.desaturate;
            (v + (self.haze_colour[k] - v) * self.haze).round().clamp(0.0, 255.0) as u8
        })
    }
}

fn srgb_to_linear(c: [u8; 3]) -> [f32; 3] {
    c.map(|v| {
        let s = v as f32 / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    })
}

/// The value below which `q` of the samples fall (0 for none).
/// [`percentile`] of `samples` and `sorted` together (`sorted` already in
/// order): the same value, found by binary search in `sorted`.
fn percentile_with(samples: &[f32], sorted: &[f32], q: f32) -> f32 {
    if sorted.is_empty() { return percentile(samples, q) }
    let mut small = samples.to_vec();
    small.sort_unstable_by(|a, b| a.total_cmp(b));
    let total = small.len() + sorted.len();
    let k = ((total - 1) as f32 * q.clamp(0.0, 1.0)) as usize;
    // The k-th smallest of two sorted lists: take i from `sorted` and
    // k + 1 − i from `small`, the largest i whose last taken isn't above
    // the first left in `small`.
    let (mut lo, mut hi) = ((k + 1).saturating_sub(small.len()), (k + 1).min(sorted.len()));
    while lo < hi {
        let i = (lo + hi).div_ceil(2);
        let j = k + 1 - i;
        if j < small.len() && sorted[i - 1].total_cmp(&small[j]).is_gt() { hi = i - 1 } else { lo = i }
    }
    let (i, j) = (lo, k + 1 - lo);
    match (i, j) {
        (0, j) => small[j - 1],
        (i, 0) => sorted[i - 1],
        (i, j) => if sorted[i - 1].total_cmp(&small[j - 1]).is_gt() { sorted[i - 1] } else { small[j - 1] },
    }
}

fn percentile(samples: &[f32], q: f32) -> f32 {
    if samples.is_empty() { return 0.0 }
    let mut v = samples.to_vec();
    let k = ((v.len() - 1) as f32 * q.clamp(0.0, 1.0)) as usize;
    let (_, at, _) = v.select_nth_unstable_by(k, |a, b| a.total_cmp(b));
    *at
}

#[cfg(test)]
mod percentile_tests {
    use super::*;
    #[test]
    fn kept_light_stays_the_sorted_light_of_what_is_kept() {
        let s = |mut v: Vec<f32>| { v.sort_unstable_by(|a, b| a.total_cmp(b)); v };
        let a = s(vec![3.0, 1.0, 2.0, 2.0, 9.0, 0.5]);
        assert_eq!(merge_sorted(&a, &s(vec![2.0, 10.0, 0.1])), s(vec![3.0, 1.0, 2.0, 2.0, 9.0, 0.5, 2.0, 10.0, 0.1]));
        // One copy each goes; values not there are ignored.
        assert_eq!(remove_sorted(&a, &s(vec![2.0, 9.0, 7.0])), s(vec![3.0, 1.0, 2.0, 0.5]));
        assert_eq!(remove_sorted(&a, &a), Vec::<f32>::new());
    }

    #[test]
    fn percentile_with_sorted_equals_percentile_of_all() {
        let mut seed = 7u64;
        let mut r = || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 40) as f32 / 1000.0 };
        for (n, m) in [(0, 5), (5, 0), (1, 1), (3, 17), (40, 9), (200, 1000), (7, 7)] {
            let a: Vec<f32> = (0..n).map(|_| r()).collect();
            let mut b: Vec<f32> = (0..m).map(|_| if m % 2 == 0 { r() } else { (r() * 10.0).round() }).collect();
            b.sort_unstable_by(|x, y| x.total_cmp(y));
            let all: Vec<f32> = a.iter().chain(&b).copied().collect();
            for q in [0.0, 0.1, 0.5, 0.75, 0.9, 1.0] {
                assert_eq!(percentile_with(&a, &b, q).to_bits(), percentile(&all, q).to_bits(), "n {n} m {m} q {q}");
            }
        }
    }
}

#[cfg(test)]
mod relief_tests {
    use super::*;
    #[test]
    fn flat_ground_gets_no_slope_shading() {
        // Flat ground, with holes (rock, walls) and edges: exactly 1, sent as none.
        let (nx, ny) = (20, 14);
        let h: Vec<i32> = (0..nx * ny).map(|i| if i % 7 == 3 { i32::MIN } else { 12 }).collect();
        assert!(relief(&h, nx, ny).iter().all(|&f| f == 1.0 && relief_w(f) == 0.0));
        // Flat ground beside a pit (a hard edge, not a slope): the same.
        let pit: Vec<i32> = (0..nx * ny).map(|i| if (6..10).contains(&(i % nx)) && (4..9).contains(&(i / nx)) { 9 } else { 12 }).collect();
        let f = relief(&pit, nx, ny);
        assert!((0..nx * ny).filter(|i| pit[*i] == 12).all(|i| f[i] == 1.0));
    }

    #[test]
    fn a_staircase_shades_as_a_smooth_bounded_slope() {
        // Ground falling one cell every 8 toward the light (−x): a little
        // brighter, the same all along (the steps don't show), within bounds;
        // the mirror image a little darker.
        let (nx, ny) = (96, 40);
        let down = |x: usize| 20 - (95 - x as i32) / 8;
        let toward: Vec<i32> = (0..nx * ny).map(|i| down(i % nx)).collect();
        let away: Vec<i32> = (0..nx * ny).map(|i| down(95 - i % nx)).collect();
        let (t, a) = (relief(&toward, nx, ny), relief(&away, nx, ny));
        let inner = |v: &[f32]| (20..76).map(|x| v[20 * nx + x]).collect::<Vec<_>>();
        let (ti, ai) = (inner(&t), inner(&a));
        let spread = |v: &[f32]| v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min);
        assert!(ti.iter().all(|&f| f > 1.05 && f <= 1.0 + RELIEF_MAX), "{ti:?}");
        assert!(ai.iter().all(|&f| f < 0.95 && f >= 1.0 - RELIEF_MAX), "{ai:?}");
        assert!(spread(&ti) < 0.03 && spread(&ai) < 0.03, "smooth along the slope: {ti:?}");
    }
}


#[cfg(test)]
mod firelight_tests {
    use super::*;

    /// Ground beyond a beam (a lintel, an eave's edge) that hides the
    /// flames' top but not the glow below it nor the flames 0.4 m up sees
    /// two parts of the fire in three, not none; a wall hides it all, even
    /// one close by the fire; and open ground sees it all.
    #[test]
    fn a_beam_hiding_only_the_flames_top_leaves_the_ground_the_glows_share() {
        let (n, nz) = (32usize, 20usize);
        let ground = || {
            let mut v = View { nx: n, ny: n, nz, cells: vec![fv_core::view::ViewCell::default(); n * n * nz], colours: vec![], tick: 0, bodies: vec![], at: [0, 0, 0], blocks: vec![], blocks_version: 0, tint: None, haze: vec![] };
            for z in 0..3 { for y in 0..n { for x in 0..n { v.cells[(z * n + y) * n + x].kind = SOLID } } }
            v.cells[(3 * n + 20) * n + 5].glow = [1.0, 0.45, 0.1];
            v
        };
        let across = |v: &mut View, x: usize, zs: std::ops::Range<usize>| { for z in zs { for y in 0..n { v.cells[(z * n + y) * n + x].kind = SOLID } } };
        // The ground's top 1 m from the fire.
        let i = (2 * n + 20) * n + 15;
        let open = ground();
        assert_eq!(fire_sees(&open, &fire_field(&open).unwrap(), i), 1.0);
        let mut beam = ground();
        across(&mut beam, 10, 6..8);
        assert_eq!(fire_sees(&beam, &fire_field(&beam).unwrap(), i), 2.0 / 3.0);
        let mut wall = ground();
        across(&mut wall, 10, 3..14);
        assert_eq!(fire_sees(&wall, &fire_field(&wall).unwrap(), i), 0.0);
        // A wall 0.25 m from the fire (within 30 cm along the glow's ray,
        // as the fire's own stones) hides it too; a low stone as close
        // doesn't.
        let mut close = ground();
        across(&mut close, 7, 3..14);
        assert_eq!(fire_sees(&close, &fire_field(&close).unwrap(), i), 0.0);
        let mut stone = ground();
        across(&mut stone, 7, 3..5);
        assert_eq!(fire_sees(&stone, &fire_field(&stone).unwrap(), i), 1.0);
    }

    #[test]
    fn firelight_pooled_on_ground_of_a_kind_found_only_far_from_the_fire_is_all_given_back() {
        // A campfire box with a glowing hearth, its ground's tops (z 4) lit
        // 1e-4 W/m² (blue) by the sky and by the fire (red, falling off),
        // those from 3 m out (+x) of another kind (porous, as grass beyond
        // a bare hearth): smoothed by kind, that kind's pools start with
        // empty rings.
        const N: usize = 110;
        let f = fv_core::scene::campfire(N, 16);
        let (cx, cy, _) = f.fire;
        let sim = fv_core::sim::Sim::new(f.world, fv_core::rad::Sky::moon());
        let mut v = fv_core::view::Viewer::new().view_sim(&sim);
        // (The world, so its view, is a whole number of bricks wide.)
        let (nx, ny) = (v.nx, v.ny);
        let plane = nx * ny;
        v.cells[(5 * ny + cy) * nx + cx].glow = [1.0, 0.5, 0.1];
        let cells: Vec<usize> = (0..plane).map(|c| 4 * plane + c).filter(|&i| v.cells[i].kind != AIR && v.cells[i + plane].kind == AIR && v.cells[i].glow == [0.0; 3]).collect();
        let far: Vec<bool> = cells.iter().map(|&i| i % nx >= cx + 30).collect();
        for (&i, &f) in cells.iter().zip(&far) { v.cells[i].kind = if f { POROUS } else { SOLID } }
        assert!(far.iter().filter(|&&f| f).count() > 100, "ground far off");
        let light: Vec<[f32; 3]> = cells.iter().map(|&i| { let d2 = ((i % nx) as f32 - cx as f32).powi(2) + ((i / nx % ny) as f32 - cy as f32).powi(2); [1e-2 / (1.0 + d2 / 25.0), 0.0, 1e-4] }).collect();
        let fires = fire_field(&v);
        let lone = vec![[0.0; 3]; cells.len()];
        let (kept, pooled) = keep_firelight(&v, &cells, light.clone(), Some(&light), lone, fires.as_ref(), 1e-3, true);
        let p = pooled.expect("light was pooled");
        let mut after = kept.clone();
        for (&k, a) in p.at.iter().zip(&p.add) { for b in 0..3 { after[k][b] += a[b] } }
        let total = |l: &[[f32; 3]], f: bool| -> f64 { l.iter().zip(&far).filter(|(_, &x)| x == f).map(|(l, _)| l.iter().sum::<f32>() as f64).sum() };
        for f in [true, false] {
            let (was, now) = (total(&light, f), total(&after, f));
            assert!((now - was).abs() <= 1e-3 * was, "the far kind {f}: {now:e} given back of {was:e}");
        }
    }

    /// Two camps 6 m apart on open ground, lit as the sim lights it: by
    /// whole packets of 1 W/m², each cell catching one with a chance
    /// falling from 0.35 a tick by e every 0.57 m (a metre out one in 17
    /// ticks, two metres one in 100), and by a steady sky. Kept over ticks
    /// (`FireHist`), the ground is drawn at its pooled light's own mean
    /// and calm; one camp put out takes its pool with it at once,
    /// the other's unmoved; a torch carried keeps its pool as it goes.
    #[test]
    fn firelight_kept_over_ticks_is_true_calm_and_follows_each_fire() {
        const N: usize = 140;
        let f = fv_core::scene::campfire(N, 16);
        let (cx, cy, _) = f.fire;
        let sim = fv_core::sim::Sim::new(f.world, fv_core::rad::Sky::moon());
        let mut v = fv_core::view::Viewer::new().view_sim(&sim);
        let (nx, ny) = (v.nx, v.ny);
        let plane = nx * ny;
        let cells: Vec<usize> = (0..plane).map(|c| 4 * plane + c).filter(|&i| v.cells[i].kind != AIR && v.cells[i + plane].kind == AIR).collect();
        let sky = [0.02f32, 0.025, 0.04];
        let chance = |d: f32| 0.35 * (-d / 5.65).exp();
        let mut seed = 12345u64;
        let mut rand = move || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as f32 / (1u64 << 31) as f32 };
        let mut hist = FireHist::default();
        // One tick: the fires at `at` (column x, y), drawn; the light of
        // each cell as drawn.
        let tick = |v: &mut View, t: u64, at: &[(usize, usize)], rand: &mut dyn FnMut() -> f32, hist: &mut FireHist| -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
            v.tick = t;
            for &i in &cells { v.cells[i + plane].glow = [0.0; 3] }
            for &(x, y) in at { v.cells[5 * plane + y * nx + x].glow = [1.0, 0.5, 0.1] }
            let light: Vec<[f32; 3]> = cells.iter().map(|&i| {
                let (x, y) = ((i % nx) as f32, (i / nx % ny) as f32);
                let hits: f32 = at.iter().map(|&(fx, fy)| if rand() < chance(((x - fx as f32).powi(2) + (y - fy as f32).powi(2)).sqrt()) { 1.0 } else { 0.0 }).sum();
                [sky[0] + hits * 0.6, sky[1] + hits * 0.3, sky[2] + hits * 0.1]
            }).collect();
            let fires = fire_field(v);
            let lone = vec![[0.0; 3]; cells.len()];
            let (mut drawn, pooled) = keep_firelight(v, &cells, light.clone(), Some(&light), lone, fires.as_ref(), 1.0, true);
            let (mut sky_q, mut near) = (vec![1.0f32; cells.len()], vec![None; cells.len()]);
            if let Some(p) = pooled {
                for (&k, a) in p.at.iter().zip(&p.add) { for b in 0..3 { drawn[k][b] += a[b] } }
                for ((&k, &q), &f) in p.at.iter().zip(&p.sky).zip(&p.seen_by) { sky_q[k] = q; near[k] = Some(f) }
            }
            let pooled = drawn.clone();
            match fires.as_ref() { Some(ff) => hist.steady(v, ff, &cells, &mut drawn, &sky_q, &near, 1.0), None => hist.clear() }
            (drawn, pooled)
        };
        let (a, b) = ((cx - 30, cy), (cx + 34, cy));
        // Cells `lo` to `hi` cells from fire `at`, nearer it than the other.
        let ring = |at: (usize, usize), other: (usize, usize), lo: f32, hi: f32| -> Vec<usize> {
            (0..cells.len()).filter(|&k| {
                let (x, y) = ((cells[k] % nx) as f32, (cells[k] / nx % ny) as f32);
                let d = |p: (usize, usize)| ((x - p.0 as f32).powi(2) + (y - p.1 as f32).powi(2)).sqrt();
                d(at) >= lo && d(at) < hi && d(at) < d(other) - 10.0
            }).collect()
        };
        let mean = |l: &[[f32; 3]], ks: &[usize]| ks.iter().map(|&k| l[k].iter().sum::<f32>()).sum::<f32>() / ks.len() as f32;
        let sky_sum: f32 = sky.iter().sum();
        let bands = [(14.0, 16.0), (19.0, 21.0), (29.0, 31.0)];
        let rings: Vec<Vec<usize>> = bands.iter().map(|&(lo, hi)| ring(a, b, lo, hi)).collect();
        for r in &rings { assert!(r.len() >= 40, "a ring of ground: {}", r.len()) }
        let (mut sums, mut pooled_sums, mut steps, mut last) = (vec![0.0f32; bands.len()], vec![0.0f32; bands.len()], Vec::new(), None::<Vec<f32>>);
        for t in 0..800u64 {
            let (drawn, pooled) = tick(&mut v, t, &[a, b], &mut rand, &mut hist);
            let now: Vec<f32> = rings.iter().map(|r| mean(&drawn, r) - sky_sum).collect();
            if t >= 200 {
                for (s, n) in sums.iter_mut().zip(&now) { *s += n / 600.0 }
                for (s, r) in pooled_sums.iter_mut().zip(&rings) { *s += (mean(&pooled, r) - sky_sum) / 600.0 }
                if let Some(l) = &last { steps.push((now[1] - l[1]).abs() / l[1]) }
            }
            last = Some(now);
        }
        // True: the drawn ring at the mean of its light as pooled tick by
        // tick, within 3 % (kept over ticks, nothing is lost or made).
        for ((&(lo, hi), s), p) in bands.iter().zip(&sums).zip(&pooled_sums) {
            assert!((s / p - 1.0).abs() <= 0.03, "{lo}-{hi} cells out: drawn {s:.4} against pooled as it comes {p:.4}");
        }
        // Calm: the ring 2 m out changes from tick to tick far less than
        // its few packets do (a tick's mean over the ring, as it comes,
        // changes by about 1 / √(its packets), here over 40 %).
        steps.sort_by(f32::total_cmp);
        let median = steps[steps.len() / 2];
        assert!(median < 0.05, "the ring 2 m out changes {median:.3} a tick");
        // A view moved and the same tick drawn again (a pan, paused): what
        // is kept is drawn on, not this tick's few packets.
        let calm = last.clone().unwrap();
        hist.frame[0] += 1;
        let (panned, _) = tick(&mut v, 799, &[a, b], &mut rand, &mut hist);
        let moved = mean(&panned, &rings[1]) - sky_sum;
        assert!((moved / calm[1] - 1.0).abs() < 0.05, "the ring 2 m out, the view moved at the same tick: {moved:.4} against {:.4}", calm[1]);
        // One camp put out: its pool gone at once, the other's unmoved.
        let near_a = ring(a, b, 14.0, 21.0);
        let near_b = ring(b, a, 14.0, 21.0);
        let before = tick(&mut v, 800, &[a, b], &mut rand, &mut hist).0;
        let after = tick(&mut v, 801, &[b], &mut rand, &mut hist).0;
        let (a0, a1) = (mean(&before, &near_a) - sky_sum, mean(&after, &near_a) - sky_sum);
        assert!(a1 <= 0.1 * a0, "the camp put out: its ground {a1:.4} of the fire's light, {a0:.4} before");
        let (b0, b1) = (mean(&before, &near_b) - sky_sum, mean(&after, &near_b) - sky_sum);
        assert!((b1 / b0 - 1.0).abs() <= 0.15, "the other camp: {b1:.4} after {b0:.4}");
        // A torch carried 3 m over open ground, a cell a tick (2 m/s): its
        // ring 1.4 to 2.1 m out drawn as before all the way.
        let mut worst = 0.0f32;
        for s in 0..30 {
            let at = (b.0, b.1 + s);
            let drawn = tick(&mut v, 802 + s as u64, &[at], &mut rand, &mut hist).0;
            let r = ring(at, (0, 0), 14.0, 21.0);
            worst = worst.max((mean(&drawn, &r) - sky_sum - b0).abs() / b0);
        }
        assert!(worst <= 0.25, "a torch carried: its pool within {worst:.3} of where it stood");
    }

    /// At dusk most of the light round a campfire is the sky's: pooling
    /// the fire's light keeps it on each cell. Ground behind a wall from
    /// the fire takes none of the fire's pool, and must still keep the
    /// skylight it has (it lost a share of it, as much as the fire's
    /// reach weighs there, and the fire's box drew darker than the land
    /// round it).
    #[test]
    fn ground_the_fire_cannot_see_keeps_its_skylight() {
        const N: usize = 110;
        let f = fv_core::scene::campfire(N, 16);
        let (cx, cy, _) = f.fire;
        let sim = fv_core::sim::Sim::new(f.world, fv_core::rad::Sky::moon());
        let mut v = fv_core::view::Viewer::new().view_sim(&sim);
        let (nx, ny) = (v.nx, v.ny);
        let plane = nx * ny;
        v.cells[(5 * ny + cy) * nx + cx].glow = [1.0, 0.5, 0.1];
        // A wall 1 m tall, 1 m east of the fire, across the box.
        for y in 0..ny { for z in 5..15 { v.cells[(z * ny + y) * nx + cx + 10].kind = SOLID } }
        let cells: Vec<usize> = (0..plane).map(|c| 4 * plane + c).filter(|&i| v.cells[i].kind != AIR && v.cells[i + plane].kind == AIR && v.cells[i].glow == [0.0; 3]).collect();
        let fires = fire_field(&v).unwrap();
        let sky = [0.15f32, 0.17, 0.23];
        let light: Vec<[f32; 3]> = cells.iter().map(|&i| {
            let d2 = ((i % nx) as f32 - cx as f32).powi(2) + ((i / nx % ny) as f32 - cy as f32).powi(2);
            let fire = if fire_sees(&v, &fires, i) > 0.0 { 2.0 / (1.0 + d2 / 25.0) } else { 0.0 };
            [sky[0] + fire, sky[1] + fire * 0.5, sky[2] + fire * 0.1]
        }).collect();
        let lone = vec![[0.0; 3]; cells.len()];
        let (kept, pooled) = keep_firelight(&v, &cells, light.clone(), Some(&light), lone, Some(&fires), 1e-3, true);
        let mut after = kept.clone();
        if let Some(p) = pooled { for (&k, a) in p.at.iter().zip(&p.add) { for b in 0..3 { after[k][b] += a[b] } } }
        let hidden: Vec<usize> = (0..cells.len()).filter(|&k| { let i = cells[k]; i % nx > cx + 10 && i % nx < cx + 25 && (i / nx % ny).abs_diff(cy) < 10 && fire_sees(&v, &fires, i) == 0.0 }).collect();
        assert!(hidden.len() > 50, "ground behind the wall: {}", hidden.len());
        let worst = hidden.iter().map(|&k| (0..3).map(|b| after[k][b] / light[k][b]).fold(f32::MAX, f32::min)).fold(f32::MAX, f32::min);
        assert!(worst >= 0.97, "ground behind the wall keeps {worst:.3} of its skylight");
        // Nor is ground it sees, beyond its middle, drawn darker than the
        // sky alone lights it.
        let seen: Vec<usize> = (0..cells.len()).filter(|&k| { let i = cells[k]; let d2 = ((i % nx) as f32 - cx as f32).powi(2) + ((i / nx % ny) as f32 - cy as f32).powi(2); d2 > FIRE_CORE * FIRE_CORE && (i % nx) < cx + 10 && fire_sees(&v, &fires, i) > 0.0 }).collect();
        assert!(seen.len() > 200, "ground the fire sees: {}", seen.len());
        let darkest = seen.iter().map(|&k| (0..3).map(|b| after[k][b] / sky[b]).fold(f32::MAX, f32::min)).fold(f32::MAX, f32::min);
        assert!(darkest >= 0.97, "ground the fire sees is drawn at {darkest:.3} of its skylight");
    }
}
