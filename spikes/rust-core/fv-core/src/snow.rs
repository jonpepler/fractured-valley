//! Lying snow: one thin booked layer over the land.
//!
//! Undisturbed snow is not cells. A valley 256 m across has 6.5 million
//! 10 cm columns, and most of them hold the same snow, so the layer keeps a
//! short list of distinct [`Pack`]s, and for each column of bricks (8 × 8
//! cells) which one lies there and how many of its 64 faces lie open to the
//! sky ([`Snow::open`]). What a column holds is its pack times that count, so
//! every sum is exact.
//!
//! **Off by default.** `Sim::snow` is `None`: nothing here runs, and a
//! world's hash and saves are as they always were.
//!
//! **When it steps.** On the weather's clock, never in a tick: [`Snow::step`]
//! takes one block of weather ([`Block`], three hours), between ticks. Whole
//! numbers only, on the CPU, in a fixed order, so every machine agrees.
//!
//! **The books.** A pack holds ice, liquid water and their heat as a cell does
//! (c·T from absolute zero, ice's chemical energy beside it:
//! `substance::ice_chemical`), so snow can pass between the layer and cells
//! as it is. All it trades is with the climate's store
//! (`Books::climate_thermal`, `climate_gas`): what falls, the sun, the sky and
//! the air's warmth, the ground's, what sublimates, and what drains out of it.
//!
//! **One block, in order:** snow falls, or rain falls into the pack; heat;
//! melting or refreezing, by the one answer its heat and mass leave; what
//! sublimates or settles as frost; settling; draining; ageing.
//!
//! The model is a single-layer version of FSM (Essery 2015, Geosci. Model
//! Dev. 8, 3867: "E15" below), with its parameters untuned.
//!
//! **Labelled gaps:**
//! - Snow on open water or a roof isn't kept: it never leaves the climate's store.
//! - The air over snow isn't stiller for being cold below (E15's stability
//!   factor is left at 1): in light wind it warms the snow too fast.
//! - One temperature for the whole pack, though its surface has its own.
//! - The first snow doesn't cool the ground's top: only a steady flow of
//!   warmth from below reaches it.
//! - A sinking pack's lost height isn't booked (under 1 J/m² for 10 kg/m²
//!   sinking 1 cm).
//! - It doesn't blow about.

use crate::cell::Cell;
use crate::chem::MELT;
use crate::gen::Rd;
use crate::ledger::{Books, Totals};
use crate::rng::Hasher;
use crate::substance::*;
use crate::tables::tables;
use crate::units::*;
use crate::world::{BrickRef, Kept, World, B};

/// Snow as it falls, kg/m³ (E15, table 2).
pub const FRESH_DENSITY: i64 = 100;
/// What it settles toward, kg/m³: cold, and melting; and how fast, h (E15,
/// equation 19 and table 2; the weight of snow above is left out there too).
pub const COLD_DENSITY: i64 = 300;
pub const WET_DENSITY: i64 = 500;
pub const SETTLES_H: i64 = 200;
/// Liquid water its pores hold, ‰ of their volume (E15, table 2).
pub const HOLDS_PERMILLE: i64 = 30;
/// Its albedo, per million: fresh, and the least it ages to; the hours it
/// ages over, cold and melting; and the new snow that makes it fresh again,
/// kg/m² (E15, equation 10 and table 2).
pub const FRESH_ALBEDO: i64 = 800_000;
pub const OLD_ALBEDO: i64 = 500_000;
pub const AGES_COLD_H: i64 = 1_000;
pub const AGES_WET_H: i64 = 100;
pub const REFRESH_KG: i64 = 10;
/// The depth over which snow comes to hide the ground, mm: tanh(depth / this)
/// of it is covered (E15, equation 13).
pub const COVER_MM: i64 = 100;
/// The albedo of the ground that shows through, per million: grass's (FAO-56).
pub const GROUND_ALBEDO: i64 = 230_000;
/// Ice's density, kg/m³, and its conductivity, mW/(m·K); a pack's is that times
/// (density / ice's)² (E15, table 1 and equation 18).
pub const ICE_DENSITY: i64 = 917;
pub const ICE_CONDUCTS: i64 = 2_240;
/// Heat to sublimate ice, kJ/kg (E15, table 1).
pub const SUBLIMATES: i64 = 2_835;
/// How the wind trades heat and vapour with snow, per million of its speed:
/// k² / (ln(10 m / z₀)·ln(2 m / 0.1 z₀)), with z₀ 0.01 m over snow and k 0.4
/// (E15, equation 22 and table 2, the stability factor at 1). The wind is at
/// 10 m; the air's temperature is taken to be at 2 m \[U\].
pub const TRADES: i64 = 3_047;
/// The air's heat capacity, J/(m³·K): 1 005 J/(kg·K) at 0 °C and 1 013.25 hPa
/// (E15's specific heat and gas constant).
pub const AIR_HOLDS: i64 = 1_299;
/// New snow this deep in one block hides a crust, µm \[U\].
pub const HIDES_CRUST_UM: i64 = 20_000;
/// The Stefan–Boltzmann constant × 10²⁶, with T in mK (CODATA, as `rad`).
const SIGMA_E26: i128 = 5_670_374;

/// What one 10 cm (one cell) face of land has lying on it.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pack {
    /// Ice and liquid water, µg.
    pub ice: i64,
    pub water: i64,
    /// Their heat, c·T from absolute zero, µJ.
    pub heat: i64,
    /// How deep it lies, µm.
    pub depth: i64,
    /// Of sunlight, per million.
    pub albedo: i64,
    /// Its surface has thawed and frozen again.
    pub crust: bool,
    /// How deep the footprints in it are, µm.
    pub trodden: i64,
}

/// The weather over one step, and the ground under the snow.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    pub ms: i64,
    pub air: Temperature,
    /// Vapour the air holds, µg a litre.
    pub vapour_ug_per_l: i64,
    /// Sunlight on the flat over the step, J/m².
    pub sun_j: i64,
    /// The share of the sky that is cloud, ‰.
    pub cloud_permille: i64,
    /// Wind at 10 m, mm/s.
    pub wind_mm_s: i64,
    /// Water falling, µm of it: as rain, and as snow.
    pub rain_um: i64,
    pub snow_um: i64,
    /// The ground some way down, and how well the soil above it passes heat
    /// up, mW/(m²·K).
    pub ground: Temperature,
    pub ground_g: i64,
}

/// What one step moved, over all the open faces, µg of water.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Moved {
    /// Came down onto lying snow, or as snow.
    pub fell: i128,
    /// Left it as vapour (less what settled as frost).
    pub sublimated: i128,
    /// Ran out at its foot.
    pub drained: i128,
    /// Reached the ground: what drained, and the rain on open faces with no snow.
    pub to_ground: i128,
}

/// e⁻ˣ in Q32, for `x` in Q32 (0 or more).
fn exp_neg(x: i128) -> i128 {
    const ONE: i128 = 1 << 32;
    const LN2: i128 = 2_977_044_472; // ln 2 in Q32
    let (k, r) = (x / LN2, x % LN2);
    if k > 40 { return 0 }
    // 1 − r(1 − r/2(1 − r/3(…))), r < 0.7: twelve terms leave under 2⁻³².
    let mut e = ONE;
    for n in (1..=12).rev() { e = ONE - (r * e >> 32) / n }
    e >> k
}
/// 1 − e^(−ms / hours), Q32.
fn gone(ms: i64, hours: i64) -> i128 { (1 << 32) - exp_neg(((ms as i128) << 32) / (hours as i128 * 3_600_000)) }
/// σT⁴, mW/m².
fn glow(t: i64) -> i64 { (SIGMA_E26 * (t as i128).pow(4) / 100_000_000_000_000_000_000_000) as i64 }

/// The clear and cloudy sky's cold: the heat radiation the ground at the air's
/// temperature loses, mW/m², by FAO-56's equation 39 (it takes the sun's share
/// of a clear sky's, here from the cloud by its equation 35: a clear hour gives
/// 0.75 of the light above the air and an overcast one 0.25).
fn sky_takes(b: &Block) -> i64 {
    // ea in Pa: vapour ρ (µg/L = mg/m³) × R T: 461.5 J/(kg·K).
    let ea = b.vapour_ug_per_l.max(0) as i128 * 4_615 * b.air.0 as i128 / 10_000_000_000;
    // 0.34 − 0.14·√(ea in kPa), × 10⁶: √(Pa/1000) = √(1000·Pa)/1000.
    let damp = 340_000 - 140 * isqrt(1_000 * ea as u64) as i64;
    // 1.35·(0.25 + 0.5·(1 − cloud))/0.75 − 0.35, × 10⁶.
    let clear = 1_350_000 * (750 - b.cloud_permille.clamp(0, 1_000) / 2) / 750 - 350_000;
    (glow(b.air.0) as i128 * damp.max(0) as i128 * clear as i128 / 1_000_000_000_000) as i64
}
fn isqrt(v: u64) -> u64 { crate::tables::isqrt(v) }

impl Pack {
    pub fn lies(&self) -> bool { self.ice > 0 || self.water > 0 }
    /// How deep its ice would be with no pores, µm, rounded up: it lies no shallower.
    fn ice_deep(&self) -> i64 { let v = FACE_MM2 * ICE_DENSITY; (self.ice * 1_000 + v - 1) / v }
    /// What more it may hold, µg: past that, what falls stays in the climate's store.
    fn room(&self) -> i64 { (MOST_UG - self.ice - self.water).max(0) }
    /// Its ice's chemical energy, µJ.
    fn chemical(&self) -> i64 { ice_chemical(Mass(self.ice)).0 }
    fn capacity(&self) -> i64 { self.ice * ICE_SPECIFIC_HEAT.0 + self.water * WATER_SPECIFIC_HEAT.0 }
    /// Its one temperature (0 °C while it holds any water).
    pub fn temperature(&self) -> Temperature {
        if self.water > 0 || self.ice <= 0 { return MELT }
        Energy(self.heat) / HeatCapacity(self.capacity())
    }
    /// kg/m³ (µg / (mm²·µm) × 10³, and 1 µg/mm³ is 1 kg/m³).
    pub fn density(&self) -> i64 { if self.depth <= 0 { 0 } else { ((self.ice + self.water) as i128 * 1_000 / (FACE_MM2 as i128 * self.depth as i128)) as i64 } }
    /// The share of the ground it hides, per million.
    pub fn cover(&self) -> i64 {
        let e = exp_neg(((2 * self.depth as i128) << 32) / (COVER_MM as i128 * 1_000));
        (((1i128 << 32) - e) * 1_000_000 / ((1i128 << 32) + e)) as i64
    }

    /// Melts or freezes to the one state its mass and energy (`heat` and the
    /// ice's chemical energy together, `e`) leave: all ice below 0 °C, all
    /// water above, or at 0 °C the share its energy has melted. Melting takes
    /// its depth with it, at the density it has; freezing fills its pores,
    /// and leaves a crust.
    fn change_phase(&mut self, e: i128) {
        let (was, m) = (self.ice, self.ice + self.water);
        let at = |c: SpecificHeat| ((Mass(m) * c) * MELT).0 as i128;
        let (frozen, thawed) = (at(ICE_SPECIFIC_HEAT) + ice_chemical(Mass(m)).0 as i128, at(WATER_SPECIFIC_HEAT));
        self.ice = if e <= frozen { m } else if e >= thawed { 0 } else { (m as i128 * (thawed - e) / (thawed - frozen)) as i64 };
        self.water = m - self.ice;
        self.heat = (e - self.chemical() as i128) as i64;
        if self.ice > was { self.crust = true }
        if self.ice < was { self.thin(was) }
    }
    /// Its depth after losing or gaining ice (it had `was`), at the density it has.
    fn thin(&mut self, was: i64) { self.depth = (self.depth as i128 * self.ice as i128 / was.max(1) as i128) as i64 }

    /// One step (module docs). What it traded with the climate goes to `x`.
    fn step(&mut self, b: &Block, x: &mut Trade) {
        let area = FACE_MM2; // 1 µm of water over a face is this many µg
        // ── what falls ────────────────────────────────────────────────────
        let e0 = self.heat as i128 + self.chemical() as i128;
        let mut hides = false;
        if b.snow_um > 0 {
            let m = (b.snow_um.min(MOST_UG / area) * area).min(self.room());
            let new = Pack { ice: m, heat: ((Mass(m) * ICE_SPECIFIC_HEAT) * b.air.min(MELT)).0, ..Pack::default() };
            if !self.lies() { self.albedo = FRESH_ALBEDO }
            self.ice += new.ice;
            self.heat += new.heat;
            let deep = m * 1_000 / (area * FRESH_DENSITY);
            self.depth += deep;
            self.trodden = (self.trodden - deep).max(0);
            hides = deep >= HIDES_CRUST_UM;
            x.fell += m;
        }
        if !self.lies() { return }
        if b.rain_um > 0 {
            let m = (b.rain_um.min(MOST_UG / area) * area).min(self.room());
            self.water += m;
            self.heat += ((Mass(m) * WATER_SPECIFIC_HEAT) * b.air.max(MELT)).0;
            x.fell += m;
        }
        let e1 = self.heat as i128 + self.chemical() as i128;
        x.heat += e1 - e0;
        self.change_phase(e1);

        // ── heat ──────────────────────────────────────────────────────────
        // What the surface gains at temperature T is A − B·(T − T₀), linear
        // about the air's temperature (0 °C if that is above it).
        let ms = b.ms as i128;
        let wind = b.wind_mm_s.max(0);
        let h = AIR_HOLDS * TRADES * wind / 1_000_000; // mW/(m²·K)
        let hr = (4 * SIGMA_E26 * (b.air.0 as i128).pow(3) / 100_000_000_000_000_000_000) as i64;
        let t0 = b.air.min(MELT);
        let over_ice = |t: Temperature| tables().saturated_over_ice_at(t);
        let slope = over_ice(t0) - over_ice(Temperature(t0.0 - 1_000)); // µg/L a K
        let short = over_ice(t0) - b.vapour_ug_per_l;
        // µg/(m²·s) a µg/L: TRADES·10⁻⁶ × mm/s; and mW/m² of it.
        let vapour = |ug_l: i64| TRADES as i128 * wind as i128 * ug_l as i128 / 1_000_000;
        let latent = |ug_l: i64| (TRADES as i128 * wind as i128 * ug_l as i128 * SUBLIMATES as i128 / 1_000_000_000) as i64;
        let seen = self.cover();
        let albedo = (self.albedo * seen + GROUND_ALBEDO * (1_000_000 - seen)) / 1_000_000;
        let sun = (b.sun_j as i128 * 1_000_000 / ms.max(1) * (1_000_000 - albedo) as i128 / 1_000_000) as i64; // mW/m²
        let a = sun - sky_takes(b) + (h + hr) * (b.air.0 - t0.0) / 1_000 - latent(short);
        let bb = (h + hr + latent(slope)).max(1);
        let teq = t0.0 + a * 1_000 / bb;
        // Between the surface and the pack's middle, mW/(m²·K): 2λ/depth.
        let rho = self.density().max(1);
        let lambda = (ICE_CONDUCTS as i128 * (rho * rho) as i128 / (ICE_DENSITY * ICE_DENSITY) as i128).max(1);
        let g = (2 * lambda * 1_000_000 / self.depth.max(1) as i128).min(1 << 30);
        let t = self.temperature().0;
        // nJ/K over the step, over a face, of mW/(m²·K).
        let over = |u: i128| u * area as i128 * ms / 1_000;
        let from_ground = over((b.ground_g as i128 * g / (b.ground_g as i128 + g).max(1)).max(0));
        let through = over(bb as i128 * g / (bb as i128 + g));
        let skin = |t: i64| (bb as i128 * teq as i128 + g * t as i128) / (bb as i128 + g);
        let cap = self.capacity().max(1) as i128;
        // Where a cold pack would end, solved with its new temperature so
        // that any length of step is stable.
        let to = if self.water > 0 { t as i128 } else { (cap * t as i128 + through * teq as i128 + from_ground * b.ground.0 as i128) / (cap + through + from_ground) };
        let (uj, end) = (1_000_000i128, to.min(MELT.0 as i128) as i64);
        let top = if skin(end) < MELT.0 as i128 { through * (teq as i128 - end as i128) / uj } else { over(bb as i128) * (teq as i128 - MELT.0 as i128) / uj };
        let foot = from_ground * (b.ground.0 as i128 - end as i128) / uj;
        // No further than melting it all, or than cooling it to what the
        // surface and the ground pull it toward.
        let m = self.ice + self.water;
        let thawed = ((Mass(m) * WATER_SPECIFIC_HEAT) * MELT).0 as i128;
        let floor = Temperature(teq.min(b.ground.0).clamp(150_000, MELT.0));
        let coldest = ((Mass(m) * ICE_SPECIFIC_HEAT) * floor).0 as i128 + ice_chemical(Mass(m)).0 as i128;
        let e = e_of(self);
        let q = (top + foot).min(thawed - e).max((coldest - e).min(0));
        x.heat += q;

        // ── melting and refreezing ────────────────────────────────────────
        self.change_phase(e + q);

        // ── to and from vapour ────────────────────────────────────────────
        if self.ice > 0 {
            let ts = skin(self.temperature().0).min(MELT.0 as i128) as i64;
            let gap = short + slope * (ts - t0.0) / 1_000;
            let dm = ((vapour(gap) * area as i128 * ms / 1_000_000_000) as i64).clamp(-self.room(), self.ice);
            let (ice, e) = (self.ice, e_of(self));
            let hot = self.temperature();
            self.ice -= dm;
            // It goes, or comes, at the pack's temperature: the heat of
            // sublimating it is in what the surface traded above.
            self.heat -= if dm == ice && self.water == 0 { self.heat } else { ((Mass(dm.abs()) * ICE_SPECIFIC_HEAT) * hot).0 * dm.signum() };
            self.thin(ice);
            x.heat += e_of(self) - e;
            x.vapour += dm;
        }

        // ── settling ──────────────────────────────────────────────────────
        let m = self.ice + self.water;
        if self.depth > 0 && m > 0 {
            let most = if self.temperature() < MELT { COLD_DENSITY } else { WET_DENSITY };
            // Density in g/m³, and the depth that leaves.
            let rho = m as i128 * 1_000_000 / (area as i128 * self.depth as i128);
            let most = most as i128 * 1_000;
            if rho < most {
                let rho = rho + ((most - rho) * gone(b.ms, SETTLES_H) >> 32);
                self.depth = (m as i128 * 1_000_000 / (area as i128 * rho)) as i64;
            }
        }

        // ── draining ──────────────────────────────────────────────────────
        // Pores: what of its depth the ice leaves, µm; a µm of water is
        // `area` µg over a face.
        let pores = (self.depth - self.ice * 1_000 / (area * ICE_DENSITY)).max(0);
        let runs = if self.ice == 0 { self.water } else { (self.water - pores * area * HOLDS_PERMILLE / 1_000).max(0) };
        if runs > 0 {
            let took = if self.ice == 0 { self.heat } else { ((Mass(runs) * WATER_SPECIFIC_HEAT) * MELT).0.min(self.heat) };
            self.water -= runs;
            self.heat -= took;
            x.heat -= took as i128;
            x.ran += runs;
        }
        if self.ice == 0 {
            // (The last µJ of a pack that has gone goes with it.)
            x.heat -= self.heat as i128;
            *self = Pack::default();
            return;
        }

        // (Rounding down, and frost in its pores, leave it no denser than ice.)
        self.depth = self.depth.max(self.ice_deep());
        // What refroze under this step's deep new snow is no crust on top.
        if hides { self.crust = false }

        // ── ageing ────────────────────────────────────────────────────────
        let hours = if self.temperature() < MELT { AGES_COLD_H } else { AGES_WET_H };
        self.albedo -= ((self.albedo - OLD_ALBEDO).max(0) as i128 * gone(b.ms, hours) >> 32) as i64;
        if b.snow_um > 0 {
            let fresh = (1i128 << 32) - exp_neg(((b.snow_um as i128) << 32) / (REFRESH_KG as i128 * 1_000));
            self.albedo += ((FRESH_ALBEDO - self.albedo).max(0) as i128 * fresh >> 32) as i64;
        }
        self.trodden = self.trodden.min(self.depth);
    }

    /// Whether it can't be: an amount out of bounds, heat below absolute zero,
    /// ice above 0 °C or water below it, or snow denser than ice.
    fn impossible(&self) -> bool {
        // (The bounds first: what's past them can overflow the sums.)
        if ![self.ice, self.water].iter().all(|m| (0..=MOST_UG).contains(m)) || !(0..=MOST_UM).contains(&self.depth) { return true }
        let melting = ((Mass(self.ice) * ICE_SPECIFIC_HEAT) * MELT + (Mass(self.water) * WATER_SPECIFIC_HEAT) * MELT).0;
        self.heat < 0 || self.depth < self.ice_deep()
            || !(0..=1_000_000).contains(&self.albedo) || !(0..=self.depth).contains(&self.trodden)
            || self.ice == 0 && *self != Pack::default()
            || self.heat > melting + ROUNDS || self.water > 0 && self.heat < melting - ROUNDS
    }
}
fn e_of(p: &Pack) -> i128 { p.heat as i128 + p.chemical() as i128 }

/// How far rounding to a whole µg of ice, at 334 µJ each, may leave a pack
/// from 0 °C while it melts, µJ (three such roundings in a step).
const ROUNDS: i64 = 1_002;
/// The most ice, or water, a face may hold, µg, and its most depth, µm: 100 m
/// of water over it, and a kilometre of new snow.
const MOST_UG: i64 = 100_000_000 * FACE_MM2;
const MOST_UM: i64 = 1_000_000_000;

/// What a face traded with the climate in a step: heat (with ice's chemical
/// energy), what fell on it, what went as vapour, what ran out of it, µg.
#[derive(Default)]
struct Trade { heat: i128, fell: i64, vapour: i64, ran: i64 }

/// The most brick columns the layer covers: 2²¹, a square 1.1 km across.
pub const MAX_COLUMNS: usize = 1 << 21;
/// The most distinct packs it keeps.
pub const MAX_PACKS: usize = 1 << 16;

/// The layer (module docs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snow {
    /// Brick columns along x and y.
    pub bx: usize,
    pub by: usize,
    /// Faces of each column that lie open: not water, not under a roof (0 to 64).
    open: Vec<u8>,
    /// Which pack lies on each column.
    at: Vec<u16>,
    /// The packs, and how many open faces hold each.
    packs: Vec<Pack>,
    faces: Vec<i64>,
    /// Water, µg, since the layer was laid: what fell onto it, what left it as
    /// vapour, what drained. What lies there is the first less the others.
    pub so_far: Moved,
}

/// Faces of a brick column.
pub const FACES: u8 = (B * B) as u8;

impl Snow {
    /// Bare land: `open` faces of each of `bx` × `by` brick columns, x first.
    pub fn new(bx: usize, by: usize, open: Vec<u8>) -> Snow {
        assert!(open.len() == bx * by && open.len() <= MAX_COLUMNS && open.iter().all(|&n| n <= FACES), "open faces for each brick column");
        let faces = vec![open.iter().map(|&n| n as i64).sum()];
        Snow { bx, by, at: vec![0; open.len()], open, packs: vec![Pack::default()], faces, so_far: Moved::default() }
    }

    /// Bare land over `w`'s box, its open faces found cell by cell from the top.
    pub fn over(w: &World) -> Snow { Snow::new(w.nx / B, w.ny / B, open_over(w)) }

    /// Finds the open faces again, for what was dug, built or flooded since
    /// ([`Snow::set_open`]).
    pub fn look_again(&mut self, w: &World, books: &mut Books) {
        for (c, n) in open_over(w).into_iter().enumerate() { self.set_open(c % self.bx * B, c / self.bx * B, n, books) }
    }

    /// Gives all that lies back to the climate.
    pub fn clear(&mut self, books: &mut Books) {
        for c in 0..self.open.len() { self.set_open(c % self.bx * B, c / self.bx * B, 0, books) }
    }

    fn column(&self, x: usize, y: usize) -> usize { y / B * self.bx + x / B }
    /// The pack on the cell column (x, y): what lies on each of the open faces of its brick column.
    pub fn at(&self, x: usize, y: usize) -> &Pack { &self.packs[self.at[self.column(x, y)] as usize] }
    /// The packs, and how many open faces hold each (in no order that means anything).
    pub fn packs(&self) -> impl Iterator<Item = (&Pack, i64)> { self.packs.iter().zip(self.faces.iter().copied()) }
    pub fn open_faces(&self) -> i64 { self.faces.iter().sum() }
    /// Bytes it takes up.
    pub fn bytes(&self) -> usize { self.open.len() + 2 * self.at.len() + self.packs.len() * (std::mem::size_of::<Pack>() + 8) }

    /// One step of weather over all of it (module docs), booked to the climate.
    pub fn step(&mut self, b: &Block, books: &mut Books) -> Moved {
        let mut moved = Moved::default();
        for (p, &n) in self.packs.iter_mut().zip(&self.faces) {
            // (One that lies on no open face now has its weather all the same: a face
            // that opens there is given it.)
            let mut x = Trade::default();
            let bare = !p.lies() && b.snow_um == 0;
            p.step(b, &mut x);
            let n = n as i128;
            books.climate_thermal -= x.heat * n;
            books.climate_gas[Gas::Vapour as usize] -= (x.fell - x.vapour - x.ran) as i128 * n;
            moved.fell += x.fell as i128 * n;
            moved.sublimated += x.vapour as i128 * n;
            moved.drained += x.ran as i128 * n;
            moved.to_ground += (x.ran + if bare { b.rain_um * FACE_MM2 } else { 0 }) as i128 * n;
        }
        for (a, d) in [(&mut self.so_far.fell, moved.fell), (&mut self.so_far.sublimated, moved.sublimated), (&mut self.so_far.drained, moved.drained), (&mut self.so_far.to_ground, moved.to_ground)] { *a += d }
        self.merge();
        moved
    }

    /// Packs that have become the same are one again, and those on no column go.
    fn merge(&mut self) {
        if self.packs.len() < 2 { return }
        let mut used = vec![false; self.packs.len()];
        for &a in &self.at { used[a as usize] = true }
        let mut order: Vec<usize> = (0..self.packs.len()).filter(|&k| used[k]).collect();
        order.sort_by_key(|&k| self.packs[k]);
        if order.len() == self.packs.len() && order.windows(2).all(|w| self.packs[w[0]] != self.packs[w[1]]) { return }
        let (mut to, mut packs, mut faces) = (vec![0u16; self.packs.len()], Vec::<Pack>::new(), Vec::<i64>::new());
        for k in order {
            if packs.last() != Some(&self.packs[k]) { packs.push(self.packs[k]); faces.push(0) }
            to[k] = (packs.len() - 1) as u16;
            faces[packs.len() - 1] += self.faces[k];
        }
        for a in self.at.iter_mut() { *a = to[*a as usize] }
        (self.packs, self.faces) = (packs, faces);
    }

    /// Gives column `c` the pack `p`. False, with nothing changed, if there
    /// are too many packs to tell apart.
    fn set(&mut self, c: usize, p: Pack) -> bool {
        if self.packs.len() >= MAX_PACKS { self.merge() }
        let (k, n) = (self.at[c] as usize, self.open[c] as i64);
        if self.packs[k] == p { return true }
        let to = match self.packs.iter().position(|q| *q == p) { Some(j) => j, None if self.packs.len() < MAX_PACKS => { self.packs.push(p); self.faces.push(0); self.packs.len() - 1 } None => return false };
        self.faces[k] -= n;
        self.faces[to] += n;
        self.at[c] = to as u16;
        true
    }

    /// Something trod on the snow at the cell column (x, y), `um` deep: the
    /// brick column keeps footprints that deep, to the millimetre below (no
    /// deeper than the snow), until new snow fills them. Its mass and heat stay.
    pub fn tread(&mut self, x: usize, y: usize, um: i64) -> bool {
        let c = self.column(x, y);
        let p = self.packs[self.at[c] as usize];
        self.set(c, Pack { trodden: p.trodden.max(um.clamp(0, p.depth) / 1_000 * 1_000), ..p })
    }

    /// Column (x, y)'s open faces are `n` now (something was dug, built or
    /// flooded there): the snow of faces that closed goes back to the climate;
    /// those that opened are given their neighbours' from it.
    pub fn set_open(&mut self, x: usize, y: usize, n: u8, books: &mut Books) {
        assert!(n <= FACES);
        let c = self.column(x, y);
        let d = n as i64 - self.open[c] as i64;
        if d == 0 { return }
        let k = self.at[c] as usize;
        let p = self.packs[k];
        books.climate_thermal -= e_of(&p) * d as i128;
        books.climate_gas[Gas::Vapour as usize] -= (p.ice + p.water) as i128 * d as i128;
        self.so_far.fell += (p.ice + p.water) as i128 * d as i128;
        self.open[c] = n;
        self.faces[k] += d;
    }

    /// Its stores, for `Sim::totals`.
    pub fn add_to(&self, t: &mut Totals) {
        for (p, n) in self.packs() {
            t.thermal += p.heat as i128 * n as i128;
            t.chemical += p.chemical() as i128 * n as i128;
            t.water_mass += (p.ice + p.water) as i128 * n as i128;
        }
    }

    /// The first pack that can't be ([`Pack::impossible`]), or whose count is wrong.
    pub fn first_impossible(&self) -> Option<Pack> {
        let mut n = vec![0i64; self.packs.len()];
        for (&a, &o) in self.at.iter().zip(&self.open) { n[a as usize] += o as i64 }
        self.packs.iter().zip(&self.faces).zip(n).find(|((p, &f), n)| p.impossible() || f != *n).map(|((p, _), _)| *p)
    }

    /// The packs that lie anywhere, in order, and each column's place among
    /// them: the same whatever order they came about in.
    fn canon(&self) -> (Vec<Pack>, Vec<u16>) {
        let mut s = self.clone();
        s.packs.push(Pack::default()); // (so that `merge` always sorts)
        s.faces.push(0);
        s.merge();
        (s.packs, s.at)
    }

    pub fn hash_into(&self, h: &mut Hasher) {
        let (packs, at) = self.canon();
        for v in [self.bx, self.by, packs.len()] { h.u64(v as u64) }
        for p in &packs { for v in [p.ice, p.water, p.heat, p.depth, p.albedo, p.crust as i64, p.trodden] { h.u64(v as u64) } }
        for (a, o) in at.iter().zip(&self.open) { h.u64(*a as u64 | (*o as u64) << 16) }
        for v in self.sums() { h.u64(v as u64); h.u64((v >> 64) as u64) }
    }
    fn sums(&self) -> [i128; 4] { [self.so_far.fell, self.so_far.sublimated, self.so_far.drained, self.so_far.to_ground] }

    /// Its bytes in a checkpoint (section `SNO1`): the size, the sums, the packs
    /// in order, then runs of columns alike (length, pack, open faces).
    pub fn export(&self, out: &mut Vec<u8>) {
        let (packs, at) = self.canon();
        for v in [self.bx, self.by, packs.len()] { out.extend_from_slice(&(v as u64).to_le_bytes()) }
        for v in self.sums() { out.extend_from_slice(&v.to_le_bytes()) }
        for p in &packs {
            for v in [p.ice, p.water, p.heat, p.depth, p.albedo, p.trodden] { out.extend_from_slice(&v.to_le_bytes()) }
            out.push(p.crust as u8);
        }
        let mut i = 0;
        let mut runs = Vec::new();
        while i < at.len() {
            let mut j = i + 1;
            while j < at.len() && (at[j], self.open[j]) == (at[i], self.open[i]) { j += 1 }
            runs.push((j - i, at[i], self.open[i]));
            i = j;
        }
        out.extend_from_slice(&(runs.len() as u64).to_le_bytes());
        for (n, a, o) in runs { out.extend_from_slice(&(n as u32).to_le_bytes()); out.extend_from_slice(&a.to_le_bytes()); out.push(o) }
    }

    /// [`Snow::export`]'s bytes, for a box of `bx` × `by` brick columns, or an
    /// error in `r` (and why): never panics, and makes nothing larger than
    /// that box needs.
    pub(crate) fn import(r: &mut Rd, bx: usize, by: usize) -> Option<Snow> {
        let size = [r.u64(), r.u64()];
        if size != [bx as u64, by as u64] { r.fail(format!("snow over {} × {} brick columns, not the box's {bx} × {by}", size[0], size[1])); return None }
        if bx * by > MAX_COLUMNS { r.fail("snow over more land than it can cover"); return None }
        let n = r.u64();
        let mut sums = [0i128; 4];
        for v in sums.iter_mut() { *v = r.book() }
        let n = r.count(n, 49, "kinds of lying snow");
        if n == 0 || n > MAX_PACKS { r.fail("no kinds of lying snow, or too many"); return None }
        let packs: Vec<Pack> = (0..n).map(|_| {
            let v: [i64; 6] = core::array::from_fn(|_| r.i64());
            Pack { ice: v[0], water: v[1], heat: v[2], depth: v[3], albedo: v[4], trodden: v[5], crust: match r.byte() { 0 => false, 1 => true, _ => { r.fail("a crust that is neither there nor not"); false } } }
        }).collect();
        if r.failed() { return None }
        if packs.iter().any(|p| p.impossible()) { r.fail("lying snow that can't be"); return None }
        if packs.windows(2).any(|p| p[0] >= p[1]) { r.fail("kinds of lying snow out of order"); return None }
        let (mut open, mut at) = (Vec::with_capacity(bx * by), Vec::with_capacity(bx * by));
        let runs = r.u64();
        for _ in 0..r.count(runs, 7, "runs of snowy columns") {
            let len = u32::from_le_bytes(r.take()) as usize;
            let (a, o) = (u16::from_le_bytes(r.take()), r.byte());
            if r.failed() { return None }
            if len == 0 || len > bx * by - at.len() || a as usize >= n || o > FACES { r.fail("a run of snowy columns out of bounds"); return None }
            if (at.last(), open.last()) == (Some(&a), Some(&o)) { r.fail("a run of snowy columns in two"); return None }
            at.resize(at.len() + len, a);
            open.resize(open.len() + len, o);
        }
        if r.failed() { return None }
        let mut faces = vec![0i64; n];
        let mut used = vec![false; n];
        for (&a, &o) in at.iter().zip(&open) { faces[a as usize] += o as i64; used[a as usize] = true }
        // What fell is what lies and what left: `Snow::so_far`.
        let lying: i128 = packs.iter().zip(&faces).map(|(p, &f)| (p.ice + p.water) as i128 * f as i128).sum();
        if at.len() == bx * by && (sums[0] != lying + sums[1] + sums[2] || sums[2] < 0 || sums[3] < sums[2]) { r.fail("lying snow that isn't what fell less what left"); return None }
        if at.len() != bx * by || used.contains(&false) { r.fail("snowy columns that don't cover the box, or snow that lies nowhere"); return None }
        Some(Snow { bx, by, open, at, packs, faces, so_far: Moved { fell: sums[0], sublimated: sums[1], drained: sums[2], to_ground: sums[3] } })
    }
}

/// The open faces of each brick column of `w`'s box, x first ([`lies_open`]).
fn open_over(w: &World) -> Vec<u8> {
    let (bx, by) = (w.nx / B, w.ny / B);
    let air = plants(w);
    let mut open = vec![0u8; bx * by];
    for (c, n) in open.iter_mut().enumerate() {
        // Down from the sky a brick at a time: each of the 64 faces is still
        // falling, or has met something solid and looks for air under it.
        let mut face = [Falling::Yes; B * B];
        let mut left = B * B;
        for bz in (0..w.bz).rev() {
            if left == 0 { break }
            let brick = w.brick_ref(c % bx, c / bx, bz);
            // (Quiet air over the land: most of a valley's box.)
            if left == B * B && matches!(brick, BrickRef::Air(_) | BrickRef::Kept(Kept::Uniform(Cell { substance: NONE, water: Mass(0), ice: Mass(0), .. }))) && face == [Falling::Yes; B * B] { continue }
            for z in (0..B).rev() {
                for (k, f) in face.iter_mut().enumerate() {
                    if matches!(f, Falling::Done(_)) { continue }
                    *f = f.past(brick.cell((z * B + k / B) * B + k % B), &air, &w.subs);
                    left -= matches!(f, Falling::Done(_)) as usize;
                }
            }
        }
        *n = face.iter().filter(|f| f.lay()).count() as u8;
    }
    open
}

/// Where a flake falling on a cell column has got to.
#[derive(Copy, Clone, PartialEq, Eq)]
enum Falling {
    /// Through air and plants.
    Yes,
    /// On something solid, a roof if there is air in this many cells under it.
    On(u8),
    /// It lies, or doesn't.
    Done(bool),
}
impl Falling {
    /// Past the next cell down.
    fn past(self, c: &Cell, air: &[bool], subs: &[Substance]) -> Falling {
        match self {
            Falling::Yes if c.open_water() && c.water.0 + c.ice.0 > FILM_UG => Falling::Done(false),
            Falling::Yes if air[c.substance as usize] || c.permeable(subs) => Falling::Yes,
            Falling::Yes => Falling::On(ROOF),
            Falling::On(_) if !c.has_solid() => Falling::Done(false),
            Falling::On(1) => Falling::Done(true),
            Falling::On(n) => Falling::On(n - 1),
            d => d,
        }
    }
    /// Whether it lies on the land, at the world's floor.
    fn lay(self) -> bool { matches!(self, Falling::Done(true) | Falling::On(_)) }
}
/// Which of `w`'s substances snow falls through: plants, as rain does.
fn plants(w: &World) -> Vec<bool> { (0..w.subs.len()).map(|k| [GRASS, LEAVES, WOOD, KINDLING].iter().any(|&p| p as usize == k)).collect() }
/// Water lying no deeper than this (1 cm \[U\]) is a wet patch snow covers, µg on a face.
const FILM_UG: i64 = 10_000 * FACE_MM2;
/// How far under something solid air makes a roof of it, cells: 2 m.
const ROOF: u8 = (2_000 / CELL_MM) as u8;

/// Whether snow falling on the cell column (x, y) of `w` would lie on the
/// land: down through air and plants (it falls through leaves, as rain does)
/// to ground that isn't open water over a centimetre deep, nor a roof: something solid with air under it.
pub fn lies_open(w: &World, x: usize, y: usize) -> bool {
    let mut f = Falling::Yes;
    let air = plants(w);
    for z in (0..w.nz).rev() { f = f.past(w.get(x, y, z), &air, &w.subs) }
    f.lay()
}
