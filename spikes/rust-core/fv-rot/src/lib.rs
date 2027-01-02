//! Spike (WO22): decomposers, rot and the soil's carbon and nitrogen.
//!
//! **Microbes are labels over matter the engine already books** (design
//! note `research/microbiology-2026-12-22/design.md` in the store, §1).
//! A cell's dry organic matter is its `solid[VOLATILE]`. This crate keeps a
//! sparse table that partitions it into metabolic litter, structural
//! litter, live decomposer biomass and humus, each with its nitrogen, plus
//! mineral N (ammonium, nitrate) inside the cell's `solid[MINERAL]`.
//! Every change of mass goes through [`book`], as an ordinary engine
//! transfer: respiration (organic matter + O₂ → CO₂ + vapour + heat) and
//! mineralisation (organic N → mineral N). So fv-core's books stay exact
//! with no new store, and the table can only ever label, never make matter.
//!
//! Off by default: nothing in fv-core knows this crate. A run turns it on by
//! holding a [`Rot`] and calling [`Rot::after_tick`] after each `Sim::step`
//! (the fast clock), or [`Rot::advance`] to skip ahead (the slow clock).

pub mod book;
pub mod kin;
pub mod maggots;
pub mod mould;
pub mod save;
pub mod spoil;
pub mod subs;

use book::{Change, Clock};
use fv_core::cell::*;
use fv_core::hide;
use fv_core::ledger::Books;
use fv_core::sim::Sim;
use fv_core::world::World;
use fv_core::substance::*;
use fv_core::units::{celsius, Temperature};
use kin::*;
use maggots::{CLUTCH, LARVAE_LEAVE};
use std::collections::BTreeMap;

/// The pools of a patch, by index.
pub const LIT_M: usize = 0;
pub const LIT_S: usize = 1;
pub const MIC: usize = 2;
pub const SOM: usize = 3;
pub const POOLS: usize = 5;
/// Live plant tissue in the cell (roots, reserves, seeds: WO25's), never
/// decayed; its N is the plant layer's own label, not ours.
pub const LIVE: usize = 4;
/// Pools with an N label (all but `LIVE`).
pub const NPOOLS: usize = 4;

/// What kind of substrate a patch is: sets its rates and what it becomes.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Leaves and grass lying as litter (fast, then slow; ends as humus).
    Litter,
    /// Dead wood (slow, needs to be wet).
    Wood,
    /// Soil: humus and the microbes in it, and its mineral N.
    Soil,
    /// A carcass's soft tissue (local substance `flesh`).
    Flesh,
    /// A food store, bread or cooked grain (local substance `food`).
    Food,
}

/// How many kinds of patch there are.
pub const KINDS: usize = 5;

/// Carbon share of the engine's organic matter (CH₁.₆O₀.₇: 12 / 24.8).
pub const C_PERMILLE: i64 = 484;

/// Parameters, with their sources (design note §3; research notes in the
/// same folder). Rates are at 25 °C, moist, aerobic.
#[derive(Clone, Debug)]
pub struct Params {
    /// Metabolic (labile) litter, at 25 °C. Fitted together with `k_lit_s`
    /// so a one-year litterbag of leaves follows Zhang et al. 2008
    /// (k = 0.0376·MAT + 0.0819 yr⁻¹) within 15 % at 5, 15 and 25 °C
    /// (`cargo run --release -p fv-rot --example calibrate`; test
    /// `calibration.rs`). Lower than CENTURY's 14.8–18.5 at optimum: here
    /// microbial biomass, necromass and humus stay in the bag, as they do
    /// in a real one.
    pub k_lit_m: PerYear,
    /// Structural (lignified) leaf litter, at 25 °C (fitted with `k_lit_m`).
    pub k_lit_s: PerYear,
    /// Dead wood, the structural pool of a `Wood` patch, at 25 °C: gives
    /// k ≈ 0.01, 0.03, 0.07 yr⁻¹ at 5, 15, 25 °C for a wet 10 cm piece,
    /// inside Harmon et al. 1986's temperate range (0.003–0.52 yr⁻¹).
    pub k_wood: PerYear,
    /// Soft tissue of a carcass once spoilage organisms have bloomed, at
    /// 25 °C: microbes only, no insects (decomposition note §4: insect-
    /// excluded carcasses keep ≥ 50 % at 300 ADD; Payne 1965, Simmons et al.
    /// 2010). Fitted in `calibration.rs`.
    pub k_flesh: PerYear,
    /// The fat in body fat, with air: enzymes must split it first, and it
    /// has no nitrogen for the microbes to grow on, so slower than flesh
    /// [approx: no measured rate for a carcass found].
    pub k_fat: PerYear,
    /// A food store's matter once mould has bloomed, at 25 °C.
    pub k_food: PerYear,
    /// C:N of soft tissue (protein C:N ≈ 3.2; with fat ≈ 4) and of bread or
    /// cooked grain (~2 % N: ≈ 25).
    pub cn_flesh: i64,
    /// Adipose tissue is ~3 % protein: ~5.6 g of N a kg dry.
    pub cn_fat: i64,
    pub cn_food: i64,
    /// Humus: RothC's HUM, at its own pace of 1 ([`kin::f_temp_humus`]),
    /// moist and bare.
    pub k_som: PerYear,
    /// Microbial death: RothC's BIO, the same way.
    pub k_death: PerYear,
    /// Microbial death on flesh and food, where a bloom of bacteria or
    /// mould turns over in days, not a year (~0.1 day⁻¹) [approx].
    pub k_death_bloom: PerYear,
    /// Nitrification, NH₄ → NO₃ (DAYCENT-style, 0.1 day⁻¹).
    pub k_nitrify: PerYear,
    /// Carbon-use efficiency, per mille: of metabolic and structural matter in
    /// flesh and food, and of humus. In litter, wood and soil what they keep
    /// of dead plants goes by its nitrogen instead ([`kin::carbon_kept`]).
    pub cue: [i64; 3],
    /// Microbial biomass C:N (8; Cleveland & Liptzin 2007), but for what
    /// grows on dead plants ([`ON_LITTER_CN`]).
    pub cn_mic: i64,
    /// Humus C:N (10–12).
    pub cn_som: i64,
    /// Half-saturation of decay by microbial biomass, as a share of the
    /// litter, per mille (`D = k·S·B/(B + K_B)`): a sterile substrate starts
    /// slowly (colonisation lag), an established one decays at k.
    pub mic_half: i64,
    /// Microbes seeded on fresh litter or wood when adopted, per mille.
    pub mic_seed: i64,
    /// Of the microbes that die in litter, wood and soil, ‰ that become humus
    /// and ‰ breathed out; the rest is microbes again. RothC's, for 20 % clay
    /// (Coleman & Jenkinson 1996): it is the same model's humus and microbes
    /// whose rates we use, and one goes with the other. In flesh and food
    /// there is no humus to form, and the dead rot with the rest.
    pub death_to_som: i64,
    pub death_breathed: i64,
    /// Whether soil rots slower the deeper it lies ([`kin::slower_with_depth`]):
    /// off for soil in a jar, to set it beside a laboratory's.
    pub by_depth: bool,
    /// A litter patch whose structural litter (the leaf's frame; metabolic
    /// litter is refilled by dead microbes all along) falls below this share
    /// of its organic matter, per mille, has become humus: its cell turns
    /// into soil.
    pub humified_below: i64,
    /// Decay without oxygen, as a share of the aerobic rate, Q16 (~0.3:
    /// soil note §5.2, Linn & Doran 1984's saturated end).
    pub anaerobic: i64,
    /// Mineral N leaching from wet litter, wood or a carcass into the soil
    /// below (per year at full wetness; ~0.1 day⁻¹) [approx].
    pub k_leach: PerYear,
    /// A carcass's soft tissue draining into the soil below as purge fluid
    /// once it has bloomed, per year at full bloom [approx: fluids carry a
    /// large share of the soft tissue into a cadaver decomposition island,
    /// Carter et al. 2007].
    pub k_purge: PerYear,
    /// Ammonia escaping from ammonium at the surface, at 25 °C and pH 8.6
    /// (scaled by [`kin::f_nh3`] for others) and moist: from a carcass's
    /// own tissue, and from soil (under a carcass, where ammonium and pH
    /// run high). Calibrated so a carcass loses 10–30 % of its N as
    /// ammonia within four weeks at 20 °C (urine-patch and aerobic-manure
    /// analogues: Laubach et al. 2013, Kirchmann & Witter 1989; no direct
    /// carcass measurement exists): 0.1 a day from tissue, 0.25 from soil
    /// give 25 % at 20 °C and 6 % at 10 °C, with the soil under it peaking
    /// near 2 200 mg NH₄-N/kg (Keenan et al. 2019: ~2 500 in 0–5 cm).
    pub k_nh3_flesh: PerYear,
    pub k_nh3_soil: PerYear,
    /// A flesh cell whose solid falls below this share of a full cell, per
    /// mille, settles into the flesh cell below (the carcass slumps). The
    /// body deflates and collapses as soon as active decay begins, its
    /// height falling well before its footprint (Payne 1965; Matuszewski et
    /// al. 2008): 85 % makes a two-cell-high carcass one cell high by about
    /// half its mass lost.
    pub slump_below: i64,
    /// Quiet patches (soil, litter, wood) step at most every this many
    /// fast-clock steps (a power of two; 1 steps every patch every step).
    pub lazy_max: u64,
    /// Lets quiet patches step lazily on the slow clock too (off: a slow
    /// step brings every cell up to date; on only to test that lazy
    /// stepping is exact, free of the fast clock's O₂ and gas exchange).
    pub lazy_on_slow_clock: bool,
    /// Blowfly larvae eat a carcass's soft tissue: a labelled stand-in
    /// until the insect layer (WO26) supplies them through `rot_take`, when
    /// this is switched off. Eggs are laid once the air is 10 °C or more;
    /// they are a bluebottle's, laid over the days it is fresh and bloated ([`maggots`]), and eat up
    /// to `larvae_rate` of the carcass's starting tissue a day at 25 °C, scaled by
    /// (T − 1)/24, up to that and level above it.
    /// A third of what they eat leaves with them as larvae (with ~10 % N);
    /// the rest they respire, excreting its N as ammonium.
    /// Calibration: Payne 1965 (open carrion 90 % gone in ~6 days at
    /// ~25 °C; insect-excluded carrion mummifies), Megyesi et al. 2005 (stage ADD).
    pub insects: bool,
    /// Per mille of the starting soft tissue a day at 25 °C, at the peak. A brood
    /// eats two thirds of it in all, as it did at 125 with the greenbottle's clock.
    pub larvae_rate: i64,
    /// Flies come back to a carcass that dried out once rain has wetted it
    /// again and the air is warm enough to lay in: dried, stalled pigs given
    /// about 10 mm of water were colonised again (Du Toit et al. 2024). How
    /// much such a brood eats, per mille of the first's appetite [U]: no
    /// figure found, but there is little left and it is poor food.
    pub later_brood: i64,
    /// Larder beetles (dermestids) eat what the larvae leave once it has
    /// dried, the same labelled stand-in, on with [`Params::insects`]: per
    /// mille of the starting soft tissue a day at 25 °C, none at 10 °C. [U]:
    /// fitted, not measured (all we found is that they "accelerate the
    /// skeletonization process at varying rates", Charabidzé et al. 2022).
    /// The target: an open carcass comes to bone at 1 300 degree-days above
    /// 0 °C, a third either way (the lead's figure, for Megyesi et al. 2005).
    pub beetle_rate: i64,
    /// Longest slow-clock sub-step while any carcass is tracked (ms).
    pub flesh_step: i64,
    /// Food left open to the air dries too on the slow clock ([`fv_core::hide`], no
    /// skin). Off by default: a store's food is wrapped or covered, and a
    /// loaf's crust slows drying far more than this bare-surface model
    /// allows (on, a 10 cm loaf dries too fast to mould at all, against
    /// Legan's ~5 days at 22 °C).
    pub food_drying: bool,
    /// Share of last step's unmet N demand fungi draw up from the soil below
    /// in a step, per mille (fungal translocation; Frey et al. 2000) [approx].
    pub draw_up: i64,
    /// How often the fast clock steps, in ticks (1 200 = one sim-minute).
    pub every: u64,
    /// Largest share any pool may lose in one sub-step, Q16 (keeps explicit
    /// steps accurate under big skips).
    pub max_share: i64,
}

impl Default for Params {
    fn default() -> Params {
        Params {
            k_lit_m: per_year_milli(2_760),
            k_lit_s: per_year_milli(1_518),
            k_wood: per_year_milli(150),
            k_som: per_year_milli(20),
            k_flesh: per_year_milli(fv_rot_rates::FLESH_A_YEAR_MILLI),
            k_fat: per_year_milli(fv_rot_rates::FAT_A_YEAR_MILLI),
            k_food: per_year_milli(fv_rot_rates::FOOD_A_YEAR_MILLI),
            cn_flesh: 4,
            cn_fat: 86,
            cn_food: 25,
            k_death: per_year_milli(660),
            k_death_bloom: per_year_milli(36_500),
            k_nitrify: per_year_milli(36_500),
            cue: [450, 300, 215],
            cn_mic: 8,
            cn_som: 11,
            mic_half: 1,
            mic_seed: 1,
            death_to_som: 116,
            death_breathed: 785,
            by_depth: true,
            humified_below: 150,
            anaerobic: ONE * 3 / 10,
            k_leach: per_year_milli(36_500),
            k_purge: per_year_milli(6_000),
            k_nh3_flesh: per_year_milli(36_500),
            k_nh3_soil: per_year_milli(3_650),
            slump_below: 850,
            lazy_max: 32,
            lazy_on_slow_clock: false,
            insects: true,
            larvae_rate: fv_rot_rates::LARVAE_RATE_PM,
            later_brood: 200,
            beetle_rate: 4,
            flesh_step: 6 * 3_600_000,
            food_drying: false,
            draw_up: 1_000,
            every: 1_200,
            max_share: ONE / 5,
        }
    }
}

/// One active cell's labels, as stored: 32-bit masses (no adoptable cell
/// holds 4.29 kg of organic matter or mineral N) and 16-bit counters, 68
/// bytes. Holds no mass of its own: `pool` partitions the cell's
/// `solid[VOLATILE]`, and `nh4 + no3` is part of its `solid[MINERAL]`
/// (checked by [`Rot::check`]). Steps work on a 64-bit [`Work`] copy.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Patch {
    pub kind: Kind,
    /// Dry mass per pool (µg).
    pub pool: [u32; POOLS],
    /// Organic N per pool (µg N), inside `pool` (none for `LIVE`).
    pub n: [u32; NPOOLS],
    pub nh4: u32,
    pub no3: u32,
    /// Organic matter when first adopted (µg): how far rot has gone.
    pub start: u32,
    /// N the microbes wanted last step and couldn't get (µg): what fungi
    /// would draw up from the soil below.
    pub n_short: u32,
    /// How much of the cell's organic matter the plant layer says is live
    /// (µg; [`Rot::set_live`]).
    pub live_target: u32,
    /// Flesh and food: the spoilage organisms' count, ln(cells per g) in
    /// 1/256 units (see [`spoil`]). Zero for litter and soil, but for grass
    /// with [`STANDS`] set: with `larvae`, how much of `pool[LIVE]` is straw
    /// ([`straw_share`]).
    pub load: i16,
    /// Wood and litter: the VTT mould index × 256 (see [`mould`]).
    pub mould: i16,
    /// The step this patch was last stepped at, modulo 256 (quiet patches
    /// step every few steps on the fast clock and catch up the time since;
    /// see [`Rot::step_in`]).
    pub last: u8,
    /// Bit 0: short of O₂ at its last step (stepped every step until it
    /// isn't). Bit 1: the plant layer has said how much here is alive
    /// (`set_live`), so the water-based guess for grass is not used.
    pub flags: u8,
    /// Flesh: the blowfly larvae's clock, degree-days above 1 °C since the
    /// eggs were laid (0 = none yet; see [`Params::insects`]).
    pub larvae: u8,
    /// How much of the cell's `solid[CHAR]` can rot (µg): dead plants' and
    /// humus's own ([`char_of`]). The rest is charcoal, or soil's inert carbon,
    /// and stays for good. (Always none in flesh and food: there it is bone, or
    /// not told apart.)
    pub rots_char: u32,
    /// Soil: the nitrogen (µg) of urine's urea that hasn't broken down yet
    /// ([`Rot::add_urea`]): neither ammonium nor any pool's.
    pub urea: u32,
    /// Soil: what alkali urea has left there as it broke down, as µg of nitrogen's worth
    /// (an equivalent an atom): what makes a urine patch give off ammonia.
    pub alkali: u32,
}

/// A patch's labels in 64-bit, for a step's arithmetic.
// A patch is 76 bytes (the budget was 64, design note §11; char that can rot is
// four of the others, and urine's urea and alkali eight).
const _: () = assert!(std::mem::size_of::<Patch>() == 76);

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Work {
    pub kind: Kind,
    pub pool: [i64; POOLS],
    pub n: [i64; POOLS],
    pub nh4: i64,
    pub no3: i64,
    pub start: i64,
    pub n_short: i64,
    pub live_target: i64,
    pub rots_char: i64,
    pub urea: i64,
    pub alkali: i64,
    /// Grass: how much of `pool[LIVE]` is dead and standing: kept from rot as
    /// live tissue is, but air-dry (µg; [`Rot::set_grass`]).
    pub standing: i64,
    pub load: i32,
    pub mould: i32,
    pub last: u8,
    pub eager: bool,
    pub reported: bool,
    /// Its brick was on the coarse level at its last step, so the time it
    /// is owed is on the slow clock.
    pub away: bool,
    /// Flesh: the larvae's clock in degree-days × 2¹⁵ (stored as the
    /// patch's `larvae` byte, whole degree-days, and its otherwise unused
    /// `mould` as the fraction, so even minute steps advance it exactly).
    pub larvae: i64,
    /// Flesh: dried out since flies last laid on it, so that if rain wets
    /// it they come again; and whether the brood on it is such a later one.
    pub dried: bool,
    pub later: bool,
    /// Soil: the ammonium and nitrate (µg of nitrogen) it was taken on with,
    /// while that is still a guess ([`Rot::give_n`]).
    pub guess: Option<(i64, i64)>,
    /// Flesh and food: the bloom gate averaged over this step (Q16), for the
    /// purge in [`Rot::exchange`] after it. Not stored.
    pub gate: i64,
    /// Mineral N (NH₄ + NO₃) averaged over this step, the mean of its start
    /// and end: what leaching in [`Rot::exchange`] drains. Not stored.
    pub n_mid: i64,
}

/// [`Patch::flags`]: the patch's brick is on the coarse level ([`Work::away`]).
pub const AWAY: u8 = 4;
/// Flesh: it has dried since flies last laid on it ([`Work::dried`]).
const DRIED: u8 = 8;
/// Flesh: the brood on it is a later one ([`Work::later`]).
const LATER: u8 = 16;
/// Grass: some of it stands dead ([`Work::standing`], kept by [`straw_share`]).
const STANDS: u8 = 32;
/// Soil: its ammonium and nitrate are still the guess it was taken on with,
/// not a count anyone kept ([`Rot::give_n`]; [`Work::guess`]). The guess is
/// kept in `load` and `mould`, which soil has no other use for.
const GUESSED: u8 = 64;

/// The ammonium and nitrate (µg of nitrogen) a soil cell with `vol` µg of
/// organic matter is taken on with: ~5 mg NH₄-N and ~10 mg NO₃-N a kg of
/// topsoil (soil note §3.3), and less in soil that holds less of it.
fn guess_n(vol: i64, soil: &Substance) -> (i64, i64) {
    let whole = (soil.full_mass.0 * soil.composition[VOLATILE] / 1_000).max(1);
    let of = |per_kg: i64| (soil.full_mass.0 as i128 * per_kg as i128 * vol.clamp(0, whole) as i128 / (1_000_000 * whole as i128)) as i64;
    (of(5), of(10))
}

/// What of `kept` µg is `straw`, in 1/2²⁴, for a patch's 24 bits that grass
/// has no other use for: exact to the µg for up to 8 g (a full cell of grass holds about 5) ([`straw_of`]).
fn straw_share(straw: i64, kept: i64) -> u32 { ((((straw as i128) << 24) + kept as i128 / 2) / kept.max(1) as i128).clamp(0, (1 << 24) - 1) as u32 }
fn straw_of(share: u32, kept: i64) -> i64 { ((kept as i128 * share as i128 + (1 << 23)) >> 24) as i64 }

fn u(v: i64) -> u32 { debug_assert!((0..=u32::MAX as i64).contains(&v), "a label out of 32-bit range: {v}"); v.clamp(0, u32::MAX as i64) as u32 }

impl Patch {
    pub fn work(&self) -> Work {
        Work {
            kind: self.kind, pool: self.pool.map(|v| v as i64), n: [self.n[0] as i64, self.n[1] as i64, self.n[2] as i64, self.n[3] as i64, 0],
            nh4: self.nh4 as i64, no3: self.no3 as i64, start: self.start as i64, standing: if self.flags & STANDS != 0 { straw_of((self.larvae as u32) << 16 | self.load as u16 as u32, self.pool[LIVE] as i64) } else { 0 }, n_short: self.n_short as i64, live_target: self.live_target as i64,
            load: if self.flags & (STANDS | GUESSED) != 0 { 0 } else { self.load as i32 },
            mould: if self.kind == Kind::Flesh || self.flags & GUESSED != 0 { 0 } else { self.mould as i32 },
            last: self.last, eager: self.flags & 1 != 0, reported: self.flags & 2 != 0, away: self.flags & AWAY != 0,
            larvae: if self.kind == Kind::Flesh { (self.larvae as i64) << 15 | self.mould as i64 } else { 0 },
            dried: self.flags & DRIED != 0, later: self.flags & LATER != 0, guess: (self.flags & GUESSED != 0).then_some((self.load as u16 as i64, self.mould as u16 as i64)),
            gate: 0, n_mid: 0, rots_char: self.rots_char as i64, urea: self.urea as i64, alkali: self.alkali as i64,
        }
    }
    pub fn store(w: &Work) -> Patch {
        debug_assert_eq!(w.n[LIVE], 0, "live tissue's N is the plant layer's, not a label here");
        debug_assert!((0..LIVE).all(|k| w.n[k] <= w.pool[k]), "more nitrogen than mass: {:?} in {:?}", w.n, w.pool);
        let straw = (w.kind == Kind::Litter && w.standing > 0).then(|| straw_share(w.standing, w.pool[LIVE]));
        Patch {
            kind: w.kind, pool: w.pool.map(u), n: [u(w.n[0]), u(w.n[1]), u(w.n[2]), u(w.n[3])], nh4: u(w.nh4), no3: u(w.no3), start: u(w.start),
            n_short: u(w.n_short), live_target: u(w.live_target), load: w.guess.map(|g| g.0.clamp(0, 65_535) as u16 as i16).unwrap_or(straw.map_or(w.load.clamp(i16::MIN as i32, i16::MAX as i32) as i16, |s| s as u16 as i16)),
            mould: if let Some(g) = w.guess { g.1.clamp(0, 65_535) as u16 as i16 } else if w.kind == Kind::Flesh { (w.larvae.clamp(0, (255 << 15) | 0x7FFF) & 0x7FFF) as i16 } else { w.mould.clamp(0, i16::MAX as i32) as i16 },
            last: w.last, flags: w.eager as u8 | (w.reported as u8) << 1 | if w.away { AWAY } else { 0 } | if w.dried { DRIED } else { 0 } | if w.later { LATER } else { 0 } | if straw.is_some() { STANDS } else { 0 } | if w.guess.is_some() { GUESSED } else { 0 }, larvae: if w.kind == Kind::Flesh { (w.larvae.clamp(0, 255 << 15) >> 15) as u8 } else { straw.map_or(0, |s| (s >> 16) as u8) },
            // (Alkali goes with ammonium: whoever took that took it too.)
            rots_char: u(w.rots_char), urea: u(w.urea), alkali: u(w.alkali.min(w.nh4)),
        }
    }
    pub fn organic(&self) -> i64 { self.pool.iter().map(|&v| v as i64).sum() }
    pub fn litter(&self) -> i64 { self.pool[LIT_M] as i64 + self.pool[LIT_S] as i64 }
}

impl Work {
    pub fn organic(&self) -> i64 { self.pool.iter().sum() }
    pub fn litter(&self) -> i64 { self.pool[LIT_M] + self.pool[LIT_S] }
    /// What of the cell's mineral matter is spoken for (µg): ammonium's and nitrate's
    /// nitrogen, and whole urea, all of it.
    pub fn mineral_n(&self) -> i64 { self.nh4 + self.no3 + urea_of(self.urea) }
}

/// The urea (µg) that holds `n` µg of nitrogen, rounded down.
fn urea_of(n: i64) -> i64 { (n as i128 * UREA_OF_N / 1_000) as i64 }

/// Litter quality per substance: lignin share of dry mass (per mille) and
/// C:N by mass. From WO25 (note of 22 Dec 03:10; Aerts 1997, Melillo et al.
/// 1982, Cornwell et al. 2008, Weedon et al. 2009): broadleaf litter C:N 50,
/// lignin 18 %; grass litter lignin 8 %; wood C:N 350, lignin 25 %. Grass's
/// C:N is 65: its dead leaves hold 0.74 % nitrogen (graminoids, the mean of 83:
/// Vergutz and others 2012, Ecological Monographs 82:205, table 2; read by
/// WO25), at this model's 48.4 % carbon.
pub fn quality(substance: u8) -> (i64, i64) {
    match substance {
        GRASS => (80, 65),
        LEAVES => (180, 50),
        WOOD | KINDLING => (250, 350),
        _ => (180, 50),
    }
}

/// Char in dead plants and in humus for each 100 000 of volatile matter: the
/// engine's own make-up of leaves, grass and wood; and of soil (20 to 40), less
/// the tenth of soil's carbon that never rots (RothC's rule, 0.049 × t of carbon
/// a hectare ^1.139, gives 0.09 for our topsoil's 88 t). In the engine char is what
/// matter leaves when it burns; unburnt, it is as much plant as the rest, and
/// rots with it. Microbes, and lost blood, have none.
const PLANT_CHAR: i64 = 26_316;
const WOOD_CHAR: i64 = 22_500;
const HUMUS_CHAR: i64 = 35_000;
/// Freed char (µg) that waits its turn while there is anything left to rot. Without
/// it, humus made a µg at a time goes short: 0.14 % less rots in a cell in minute steps
/// than in ten-minute ones, and 2 % less in a 5 cm cell. A floor against rounding, not an
/// amount of char in soil: it is the same in a cell of any size.
const CHAR_IN_HAND: i64 = 100;

/// `volatile` µg with the char that goes with it at `ratio`: dry matter, which is
/// what is 48.4 % carbon ([`C_PERMILLE`]).
fn with_char(volatile: i64, ratio: i64) -> i64 { volatile + (volatile as i128 * ratio as i128 / 100_000) as i64 }

/// The plant tissue's ratio in a patch of this kind.
fn tissue_char(kind: Kind) -> i64 { match kind { Kind::Wood => WOOD_CHAR, Kind::Flesh | Kind::Food => 0, _ => PLANT_CHAR } }

/// The char (µg) that goes with what a patch holds, by its pools.
pub(crate) fn char_of(p: &Work, cn_mic: i64) -> i64 {
    let tissue = tissue_char(p.kind);
    if tissue == 0 { return 0 }
    let soft = protein(p.pool[LIT_M], p.n[LIT_M], cn_mic);
    (((p.pool[LIT_M] - soft + p.pool[LIT_S] + p.pool[LIVE]) as i128 * tissue as i128 + p.pool[SOM] as i128 * HUMUS_CHAR as i128 + 50_000) / 100_000) as i64
}

/// N in `dry` µg of organic matter, char and all, of C:N `cn` (by mass).
pub fn n_of_dry(dry: i64, cn: i64) -> i64 { (dry as i128 * C_PERMILLE as i128 / (1_000 * cn.max(1) as i128)) as i64 }

/// A cell's solid's mean temperature (surface and core together), or its
/// gas's if it holds no solid: 64-bit, close to a milli-kelvin.
pub fn mean_solid_temperature(c: &Cell, subs: &[Substance]) -> Temperature {
    let cap = c.solid_capacity(subs).0;
    if cap <= 0 { return c.gas_temperature() }
    let e = c.skin.0 + c.solid_energy.0;
    // T [mK] = e·10⁶ / cap (128-bit: dividing cap first was off for small solids).
    Temperature(((e as i128 * 1_000_000) / cap as i128) as i64)
}

/// The dead share of a GRASS cell, Q16, from its water (WO25's rule,
/// `fv_plants::grass::live_mass`, copied to avoid a dependency): live
/// tissue holds 1 200 ‰ of its dry mass as water, dead air-dry 150 ‰, so
/// live = (water − dry·150‰)·1000/(1200 − 150), clamped to [0, dry].
pub fn dead_share(c: &Cell) -> i64 {
    let dry = c.solid_mass().0;
    if dry <= 0 { return 0 }
    let live = (((c.water.0 + c.ice.0) as i128 - dry as i128 * 150 / 1_000) * 1_000 / (1_200 - 150)).clamp(0, dry as i128) as i64;
    ((dry - live) as i128 * kin::ONE as i128 / dry as i128) as i64
}

/// Water in dead grass still standing, ‰ of its dry mass: air-dry [U]. It is
/// what the plants (fv-plants) keep such grass at, and has to agree with them.
const STANDING_WATER: i128 = 120;

/// The cell as its rotting matter alone sees it: `live` µg of the volatile
/// part of what is kept from rot taken out, with the rest of that tissue and
/// the water it holds, so the dead share's wetness isn't the living grass's:
/// 1 200 ‰ of its dry mass in live tissue (as [`dead_share`]), and
/// [`STANDING_WATER`] in the `standing` µg of it that are dead.
/// With no dead organic matter left (all of it live), it reads dry: there
/// is nothing dead to be wet.
fn dead_view(c: &Cell, p: &Work, subs: &[Substance]) -> Cell {
    let mut d = *c;
    let live = p.pool[LIVE].min(d.solid[VOLATILE].0).max(0);
    let standing = p.standing.clamp(0, live);
    if live > 0 && live == d.solid[VOLATILE].0 { d.water.0 = 0; d.ice.0 = 0; return d }
    // The live pool is the tissue's volatile part: its char and mineral
    // parts (grass's make-up, WO25's) and its water go with it.
    let [v, ch, mn] = subs[GRASS as usize].composition;
    let v = v.max(1);
    let of = |what: i64, k: i64| (what as i128 * k as i128 / v as i128) as i64;
    let part = |k: i64| of(live, k);
    d.solid[VOLATILE].0 -= live;
    d.solid[CHAR].0 -= part(ch).min(d.solid[CHAR].0.max(0));
    d.solid[MINERAL].0 -= part(mn).min(d.solid[MINERAL].0.max(0));
    let (green, straw) = (of(live - standing, v + ch + mn), of(standing, v + ch + mn));
    let its = (green as i128 * 1_200 + straw as i128 * STANDING_WATER) / 1_000;
    let of_water = its.min(d.water.0.max(0) as i128) as i64;
    d.water.0 -= of_water;
    d.ice.0 -= (its - of_water as i128).min(d.ice.0.max(0) as i128) as i64;
    d
}

/// CENTURY's metabolic share of fresh litter, Fm = 0.85 − 0.018·(L/N) with
/// L and N in % of dry mass, per mille, at least 0 (Parton et al. 1987).
pub fn metabolic_share(lignin_pm: i64, cn: i64) -> i64 {
    // L/N = lignin_pm / n_pm with n_pm = 484 / cn.
    let l_over_n_x1000 = lignin_pm * cn.max(1) * 1_000 / C_PERMILLE;
    (850 - 18 * l_over_n_x1000 / 1_000).clamp(0, 850)
}

/// Carbon to nitrogen, by mass, of microbes that grow on dead plants: the one
/// that the carbon they keep ([`kin::carbon_kept`]) was fitted with (Manzoni
/// and others 2008 set their microbes' N:C at 0.1), so the two go together.
const ON_LITTER_CN: i64 = 10;

/// Of the carbon that microbes keep of anything rotting in litter, wood and
/// soil, ‰ that is humus at once; the rest is microbes. RothC's (Coleman &
/// Jenkinson 1996), whose humus and microbes these are.
const HUMUS_OF_KEPT: i64 = 540;

/// [`kin::slower_with_depth`], Q16, by how many cells of soil lie over one.
fn depth_share(over: usize) -> i64 {
    const N: usize = 1_500 / CELL_MM as usize;
    static BY_CELL: std::sync::OnceLock<[i64; N]> = std::sync::OnceLock::new();
    BY_CELL.get_or_init(|| std::array::from_fn(|k| (kin::slower_with_depth((k as f64 + 0.5) * CELL_MM as f64 / 10.0) * ONE as f64).round() as i64))[over.min(N - 1)]
}

/// How many cells of soil lie over the one at `at` now, to 1.5 m.
fn soil_over(w: &World, at: [usize; 3]) -> usize {
    (at[2] + 1..w.nz).take(1_500 / CELL_MM as usize).take_while(|&z| w.get(at[0], at[1], z).substance == SOIL).count()
}

/// Carbon to nitrogen of blood, by mass: nearly all of its dry matter is
/// protein, 16 % nitrogen (Jones's 6.25), at this model's 48.4 % carbon.
const SOFT_CN: i64 = 3;

/// How much of a pool of `dry` µg holding `n` µg of nitrogen is protein: none
/// at the richness of dead microbes (C:N `cn_mic`), all at [`SOFT_CN`], in a
/// straight line between, as a mixture of the two.
fn protein(dry: i64, n: i64, cn_mic: i64) -> i64 {
    let (poor, all) = (n_of_dry(dry, cn_mic), n_of_dry(dry, SOFT_CN));
    if n <= poor || all <= poor { return 0 }
    (dry as i128 * (n - poor).min(all - poor) as i128 / (all - poor) as i128) as i64
}

/// Rot shared with the engine's CPU phase (see [`Rot::install`]).
pub type Shared = std::sync::Arc<std::sync::Mutex<Rot>>;

/// A day still to come: its rain (µm), and its mean temperature,
/// humidity (‰) and sunlight on open ground (J/m²) if those are given.
#[derive(Copy, Clone, Debug)]
struct Ahead { rain_um: i64, air: Option<(Temperature, i64, i64)> }

/// The decomposers: a sparse table of active cells. Iterated in coordinate
/// order, so a run is deterministic.
#[derive(Clone, Debug, Default)]
pub struct Rot {
    pub params: Params,
    pub patches: BTreeMap<[usize; 3], Patch>,
    /// Steps refused by the books (should stay zero; counted, not hidden).
    pub refused: u64,
    /// Cells turned from litter into soil.
    pub humified: u64,
    /// Steps taken (both clocks): the "when" of the rounding coin.
    pub steps: u64,
    /// Whether solid matter appeared in or vanished from a cell since this
    /// was last cleared (a carcass's emptied cell became air): the engine's
    /// ground for falling bodies must be rebuilt.
    pub solid_changed: bool,
    /// Carcass cells that settled into the cell below.
    pub settled: u64,
    /// [`Rot::adopt_surface`] was used: living ground isn't tracked, so what
    /// has died since is looked for at each skip.
    surface: bool,
    /// Soil that never had anything growing on it, as generated (derived:
    /// so each such cell is looked up once).
    always_bare: std::collections::BTreeSet<[usize; 3]>,
    /// Water run out of carcasses into the ground (µg).
    pub seeped: i64,
    /// Rain taken up by carcasses, and by the soil under them (µg).
    pub wetted: i64,
    pub watered: i64,
    /// The weather given for the days to come, and how far into the first of
    /// them it is (ms). See [`Rot::weather_ahead`].
    days: std::collections::VecDeque<Ahead>,
    day_ms: i64,
    /// The topmost carcass cell of each column, for rain: worked out again
    /// when a carcass cell comes or goes, and at each [`Rot::advance`]
    /// (`patches` can be changed from outside between them). Derived.
    tops: Option<Vec<[usize; 3]>>,
    /// Dry organic matter gone to gas, by kind ([`Kind`] as index), and
    /// the part of it fermented without O₂ (µg).
    pub respired: [i64; KINDS],
    pub fermented: [i64; KINDS],
    /// Water dried off carcasses on the slow clock (µg).
    pub dried: i64,
    /// N gone to the air as ammonia (µg N).
    pub volatilised: i64,
    /// Soft tissue eaten by the blowfly larvae stand-in (µg), and the water
    /// that left with them.
    pub eaten: i64,
    pub carried: i64,
    /// Time (ms) since rot started at the end of each of the last 256
    /// steps (indexed by step modulo 256): what a patch stepped less often
    /// is owed when its turn comes.
    pub ends: Vec<i64>,
    /// The clock of the last step (see [`Rot::step_in`]).
    pub last_clock: Option<Clock>,
    /// The length of the last step that let time pass (ms).
    pub last_dt: i64,
    /// Carcass coat colours (sRGB) by cell, for the fur cover
    /// ([`Rot::set_coat`]); the default is a roe-like grey-brown.
    pub coats: BTreeMap<[usize; 3], [u8; 3]>,
    /// The columns that living plants cover, once told ([`Rot::set_covered`]).
    covered: Option<std::collections::BTreeSet<[usize; 2]>>,
}

/// The most sunlight a day may bring, J/m²: 1 361 W/m² above the air, for all of it.
pub(crate) const MOST_SUN: i64 = 120_000_000;

/// The mean over a day and night of light held at what it is at noon, ‰: 1/π, for a sun that is
/// up half the day and climbs and sinks as a sine [own].
const DAY_OF_NOON: i64 = 318;

impl Rot {
    pub fn new() -> Rot { Rot { params: Params::default(), ..Rot::default() } }

    /// Says which columns living plants cover now, and so that the rest are bare
    /// (paths, burnt or dug ground). Humus rots at 0.6 of its pace under plants
    /// ([`kin::UNDER_PLANTS`]). For the plants to say as often as cover changes:
    /// RothC takes it month by month. Until told, all ground is bare; whoever
    /// hands over live matter ([`Rot::set_live`] and the like) and never says
    /// this is stopped in a debug build, as its soil would rot 1.7 times too fast.
    pub fn set_covered(&mut self, columns: impl IntoIterator<Item = [usize; 2]>) { self.covered = Some(columns.into_iter().collect()) }

    /// Whether anyone has said what living plants cover ([`Rot::set_covered`]).
    pub fn knows_cover(&self) -> bool { self.covered.is_some() }

    /// Whether living plants cover the column at `[x, y]` ([`Rot::set_covered`]).
    pub fn is_covered(&self, column: [usize; 2]) -> bool { self.covered.as_ref().is_some_and(|c| c.contains(&column)) }

    /// The coat colour (sRGB) of the carcass cell at `at`, for its fur cover
    /// (WO24's bodies pass the animal's own when it dies).
    pub fn set_coat(&mut self, at: [usize; 3], coat: [u8; 3]) { self.coats.insert(at, coat); }

    /// Starts tracking the cell at `at` from what it holds now. Returns
    /// whether it holds anything decomposers can live on.
    pub fn adopt(&mut self, sim: &Sim, at: [usize; 3]) -> bool { self.adopt_as(sim, at, *sim.world.get(at[0], at[1], at[2])) }

    /// [`Rot::adopt`], taking the cell to hold `c`.
    fn adopt_as(&mut self, sim: &Sim, at: [usize; 3], c: Cell) -> bool {
        // Soil already tracked goes on as it is: starting it again would lose
        // the nitrogen it has gained and been given.
        if c.substance == SOIL && self.patches.get(&at).is_some_and(|p| p.kind == Kind::Soil) { return true }
        let vol = c.solid[VOLATILE].0;
        if vol <= 0 { return false }
        let p = &self.params;
        let table = &sim.world.subs;
        let kind = match c.substance {
            LEAVES | GRASS => Kind::Litter,
            WOOD | KINDLING => Kind::Wood,
            SOIL => Kind::Soil,
            s if subs::is_tissue(table, s) => Kind::Flesh,
            s if subs::is_food(table, s) => Kind::Food,
            _ => return false,
        };
        let (mut load, mut start, mut larvae) = (0, vol, 0);
        let mut pool = [0i64; POOLS];
        let mut n = [0i64; POOLS];
        let (mut nh4, mut no3) = (0, 0);
        match kind {
            Kind::Litter | Kind::Wood => {
                let (lig, cn) = quality(c.substance);
                let mic = (vol * p.mic_seed / 1_000).max(1).min(vol);
                let rest = vol - mic;
                let fm = if kind == Kind::Wood { 0 } else { metabolic_share(lig, cn) };
                pool[LIT_M] = rest * fm / 1_000;
                pool[LIT_S] = rest - pool[LIT_M];
                pool[MIC] = mic;
                // The fresh tissue's N, given more to the metabolic part
                // (CENTURY: structural C:N 150, the rest metabolic).
                let n_total = n_of_dry(with_char(vol, tissue_char(kind)), cn);
                n[MIC] = (mic * C_PERMILLE / 1_000 / p.cn_mic).min(n_total);
                let n_s = n_of_dry(with_char(pool[LIT_S], tissue_char(kind)), 150).min(n_total - n[MIC]);
                n[LIT_S] = n_s;
                n[LIT_M] = n_total - n[MIC] - n_s;
            }
            Kind::Flesh | Kind::Food => {
                let sp = spoil::guild(kind);
                // No two stores start alike: each cell's starting count is
                // spread by up to half a decade, seeded from where it is.
                load = sp.start + (dither(key(at), 0, 9) % (spoil::LN10 as u32 / 2)) as i32;
                let fat = subs::is_fat(table, c.substance);
                let cn = if fat { p.cn_fat } else if kind == Kind::Flesh { p.cn_flesh } else { p.cn_food };
                let mic = (vol * p.mic_seed / 1_000).max(1).min(vol);
                pool[MIC] = mic;
                // Fat's cells and fibres rot as flesh does; the fat itself
                // more slowly (`k_fat`), and it holds no nitrogen: a cell of it, or
                // what a small body has mixed into its flesh.
                let mixed = if kind == Kind::Flesh && !fat { hide::fat_in(&c, table) } else { 0 };
                pool[LIT_S] = if fat { (vol - mic) * 960 / 1_000 } else { mixed.min(vol - mic) };
                pool[LIT_M] = vol - mic - pool[LIT_S];
                n[MIC] = n_of_dry(mic, p.cn_mic).min(n_of_dry(vol - mixed, cn));
                n[LIT_M] = n_of_dry(vol - mixed, cn) - n[MIC];
                // Remains or bone found lying there (a save, a scene): its
                // char part, which rot doesn't touch, says how much soft
                // tissue it had, so it isn't taken for fresh.
                if subs::is_old(table, c.substance) {
                    let [v0, c0, _] = if fat { subs::fat() } else { subs::flesh() }.composition;
                    start = vol.max((c.solid[CHAR].0 as i128 * v0 as i128 / c0 as i128) as i64);
                    load = sp.max;
                    larvae = (LARVAE_LEAVE << 15) + 1;
                }
            }
            Kind::Soil => {
                // Microbes ~2 % of soil organic C (Anderson & Domsch 1989).
                pool[MIC] = vol * 20 / 1_000;
                pool[SOM] = vol - pool[MIC];
                n[MIC] = pool[MIC] * C_PERMILLE / 1_000 / p.cn_mic;
                n[SOM] = n_of_dry(with_char(pool[SOM], HUMUS_CHAR), p.cn_som);
                let (a, b) = guess_n(vol, &table[SOIL as usize]);
                (nh4, no3) = (a.min(c.solid[MINERAL].0 / 4), b.min(c.solid[MINERAL].0 / 4));
            }
        }
        if kind == Kind::Flesh { self.tops = None }
        let cn_mic = self.params.cn_mic;
        let mut new = Work { kind, pool, n, nh4, no3, start, load, n_short: 0, live_target: 0, standing: 0, mould: 0, gate: 0, n_mid: 0, rots_char: 0, urea: 0, alkali: 0,
            // A new patch owes no time yet (counted from the end of the last
            // step); one already tracked keeps what it is owed.
            last: self.patches.get(&at).map_or(self.steps.wrapping_sub(1) as u8, |p| p.last), eager: false,
            reported: self.patches.get(&at).is_some_and(|q| q.flags & 2 != 0),
            away: self.patches.get(&at).is_some_and(|q| q.flags & AWAY != 0),
            dried: self.patches.get(&at).is_some_and(|q| q.kind == Kind::Flesh && q.flags & DRIED != 0),
            later: self.patches.get(&at).is_some_and(|q| q.kind == Kind::Flesh && q.flags & LATER != 0),
            guess: (kind == Kind::Soil).then_some((nh4, no3)),
            larvae: self.patches.get(&at).filter(|q| q.kind == Kind::Flesh && kind == Kind::Flesh).map_or(larvae, |q| q.work().larvae) };
        // (Fresh plant matter's own, the first microbes on it counted as plant.)
        let own = if matches!(kind, Kind::Litter | Kind::Wood) { with_char(vol, tissue_char(kind)) - vol + 1 } else { char_of(&new, cn_mic) };
        new.rots_char = own.min(c.solid[CHAR].0.max(0));
        self.patches.insert(at, Patch::store(&new));
        // Its nitrogen and fluids go into the ground, so that's tracked too.
        if kind != Kind::Soil && c.substance != GRASS { self.adopt_ground(sim, at) }
        true
    }

    /// Adopts every cell in the world that is surely dead matter
    /// ([`Rot::dead_for_sure`]) and isn't tracked yet, so it can be called
    /// again as things die: what is rotting already goes on from where it is.
    /// Returns how many it took. ([`Rot::adopt`] by itself starts a cell
    /// afresh.)
    pub fn adopt_all(&mut self, sim: &Sim) -> usize {
        let w = &sim.world;
        let mut n = 0;
        for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
            let at = [x, y, z];
            if !self.patches.contains_key(&at) && Self::dead_for_sure(sim, at) && self.adopt(sim, at) { n += 1 }
        }}}
        n
    }

    /// [`Rot::adopt_all`], but of the soil only what lies under or beside
    /// dead matter: what it rots into. For a generated valley, where nearly
    /// every cell of soil has only living grass on it. That soil is taken as
    /// steady, as the deeper soil is: what decays there is made good by
    /// roots, and in a cell rot tracks nothing would add it, so a valley
    /// tracked whole would lose its humus year by year (and takes a hundred
    /// times as long to skip through). Returns how many it took.
    pub fn adopt_surface(&mut self, sim: &Sim) -> usize {
        use fv_core::world::{BrickRef, Kept, World, B, BRICK_CELLS};
        self.surface = true;
        let (w, before) = (&sim.world, self.patches.len());
        // Everything that can surely be dead but bare soil.
        let table: Vec<bool> = (0..w.subs.len()).map(|s| s as u8 == LEAVES || subs::is_tissue(&w.subs, s as u8) || subs::is_food(&w.subs, s as u8)).collect();
        let maybe = |c: &Cell| table.get(c.substance as usize).copied().unwrap_or(false);
        // By bricks: most of a valley's are all one thing, or few, and hold
        // none, which their list of cells says without looking at each.
        for bz in 0..w.nz / B { for by in 0..w.ny / B { for bx in 0..w.nx / B {
            let none = match w.brick_ref(bx, by, bz) {
                BrickRef::Cells(cells) => !cells.iter().any(maybe),
                BrickRef::Air(c) | BrickRef::Kept(Kept::Uniform(c)) => !maybe(c),
                BrickRef::Kept(Kept::Palette { cells, .. }) => !cells.iter().any(maybe),
                BrickRef::Kept(Kept::Mixed { base, cells }) => !maybe(base) && !cells.iter().any(|(_, c)| maybe(c)),
            };
            if none { continue }
            for l in 0..BRICK_CELLS {
                let (x, y, z) = World::local_xyz(l);
                let at = [bx * B + x, by * B + y, bz * B + z];
                if maybe(w.get(at[0], at[1], at[2])) && !self.patches.contains_key(&at) && Self::dead_for_sure(sim, at) { self.adopt(sim, at); }
            }
        }}}
        self.patches.len() - before
    }

    /// Tracks soil that has lost what grew on it: turf or a tree burnt away
    /// or cleared, or soil laid bare by digging. No roots make good what
    /// decays there any more, so its humus runs down. Only for a generated
    /// valley (told by what grew there as it was generated), and only in the
    /// bricks something has changed. [`Rot::advance`] does this itself once
    /// [`Rot::adopt_surface`] has been called. Returns how many it took.
    ///
    /// Labelled gaps: the dead roots are taken as humus, which rots more
    /// slowly than fresh roots do; soil that greens over again stays tracked.
    pub fn adopt_laid_bare(&mut self, sim: &Sim) -> usize {
        use fv_core::world::{BrickRef, GenSource, Kept, World, B, BRICK_CELLS};
        let w = &sim.world;
        let Some(src) = w.gen.as_ref() else { return 0 };
        let src: &GenSource = src;
        let before = self.patches.len();
        // Living turf: at least a tenth of a full cell's tissue.
        let turf = w.subs[GRASS as usize].full_mass.0 * w.subs[GRASS as usize].composition[VOLATILE] / 1_000 / 10;
        let grows = |c: &Cell| c.substance == WOOD || c.substance == GRASS && c.solid[VOLATILE].0 >= turf;
        let mut keys: std::collections::BTreeSet<[i32; 3]> = src.edits.keys().into_iter().map(|k| [k[0] - src.corner[0], k[1] - src.corner[1], k[2] - src.corner[2]]).collect();
        keys.extend(w.index.keys.iter().copied());
        for k in keys {
            if (0..3).any(|a| k[a] < 0 || k[a] as usize >= [w.nx, w.ny, w.nz][a] / B) { continue }
            let (bx, by, bz) = (k[0] as usize, k[1] as usize, k[2] as usize);
            // All air or all rock, say: no soil to lay bare.
            let soil = |c: &Cell| c.substance == SOIL;
            if !match w.brick_ref(bx, by, bz) {
                BrickRef::Cells(cells) => cells.iter().any(soil),
                BrickRef::Air(c) | BrickRef::Kept(Kept::Uniform(c)) => soil(c),
                BrickRef::Kept(Kept::Palette { cells, .. }) => cells.iter().any(soil),
                BrickRef::Kept(Kept::Mixed { base, cells }) => soil(base) || cells.iter().any(|(_, c)| soil(c)),
            } { continue }
            // This brick and the one over it as generated, if asked for.
            let mut made = [None, None];
            for l in 0..BRICK_CELLS {
                let (x, y, z) = World::local_xyz(l);
                let at = [bx * B + x, by * B + y, bz * B + z];
                if at[2] + 1 >= w.nz || !soil(w.get(at[0], at[1], at[2])) { continue }
                let over = w.get(at[0], at[1], at[2] + 1);
                if soil(over) || grows(over) || self.patches.contains_key(&at) || self.always_bare.contains(&at) { continue }
                // What was there as generated?
                let up = [k[0], k[1], k[2] + (z + 1 == B) as i32];
                let g = &mut made[(z + 1 == B) as usize];
                let was = *g.get_or_insert_with(|| src.gen.brick(src.gkey(up))).cell((((z + 1) % B) * B + y) * B + x);
                if grows(&was) || soil(&was) { self.adopt(sim, at); } else { self.always_bare.insert(at); }
            }
        }
        self.patches.len() - before
    }

    /// Tracks the soil a dead thing at `at` drains and rots into, if rot
    /// doesn't yet: under it (through turf and leaves) and on its four sides.
    fn adopt_ground(&mut self, sim: &Sim, at: [usize; 3]) {
        let w = &sim.world;
        if at[2] == 0 { return }
        let g = book::ground_under(w, [at[0], at[1], at[2] - 1]);
        if w.get(g[0], g[1], g[2]).substance != SOIL { return }
        for (dx, dy) in [(0i64, 0i64), (-1, 0), (1, 0), (0, -1), (0, 1)] {
            let (x, y) = (g[0] as i64 + dx, g[1] as i64 + dy);
            if x < 0 || y < 0 || x >= w.nx as i64 || y >= w.ny as i64 { continue }
            let q = [x as usize, y as usize, g[2]];
            if w.get(q[0], q[1], q[2]).substance == SOIL && !self.patches.contains_key(&q) { self.adopt(sim, q); }
        }
    }

    /// Whether a cell is surely dead matter, by the rules agreed with WO25
    /// (plants): soil, flesh and food, and LEAVES lying on the ground (the
    /// cell below holds solid that isn't plant). Never WOOD or GRASS, which
    /// may be live trees and meadows: adopt dead wood and dead grass one
    /// by one with [`Rot::adopt`] when the plant layer says they're dead.
    pub fn dead_for_sure(sim: &Sim, at: [usize; 3]) -> bool {
        let w = &sim.world;
        let c = w.get(at[0], at[1], at[2]);
        match c.substance {
            SOIL => true,
            LEAVES => {
                if at[2] == 0 { return true }
                let below = w.get(at[0], at[1], at[2] - 1);
                below.solid_mass().0 > 0 && !matches!(below.substance, NONE | LEAVES | GRASS | WOOD | KINDLING)
            }
            WOOD | KINDLING | GRASS => false,
            s => subs::is_tissue(&w.subs, s) || subs::is_food(&w.subs, s),
        }
    }

    /// Call after every `Sim::step`: steps the fast clock every
    /// `params.every` ticks, booked locally.
    pub fn after_tick(&mut self, sim: &mut Sim) {
        if self.params.every == 0 || sim.world.tick % self.params.every != 0 { return }
        let dt = self.params.every as i64 * fv_core::world::TICK.0;
        // Rot is the world's own change, as it is run inside the tick
        // (`install`): it doesn't make the steady light trace afresh.
        let edited = sim.steady_stale();
        self.step(sim, dt, Clock::Local);
        if !edited { sim.writes_are_physics() }
    }

    /// Runs rot inside the engine's tick, in fv-core's CPU phase slot (after
    /// bodies, before the books close), on the same cadence as
    /// [`Rot::after_tick`]. The engine keeps a handle on `rot`; lock it
    /// between ticks to adopt cells, read covers or set live roots, and
    /// drop the guard before the next `Sim::step`. If the world's cells are
    /// kept elsewhere (a GPU cells hook), sync them into `sim.world` before
    /// `adopt` or `set_live`, which read it. When
    /// rot takes or slumps solid matter, the phase tells the engine to
    /// rebuild its bodies. The slot is refused while levels are on.
    pub fn install(sim: &mut Sim, rot: Shared) {
        sim.cpu_phase = Some(Box::new(move |w, books| {
            // A guard still held across `Sim::step` would deadlock here; and
            // a rot that panicked mid-step must not carry on half-booked.
            let mut r = match rot.try_lock() {
                Ok(r) => r,
                Err(std::sync::TryLockError::WouldBlock) => panic!("unlock rot before Sim::step"),
                Err(std::sync::TryLockError::Poisoned(_)) => panic!("rot panicked in an earlier step"),
            };
            let every = r.params.every;
            // The slot runs before the tick count moves on; `after_tick` sees
            // it after, so this is the same cadence.
            if every == 0 || (w.tick + 1) % every != 0 { return false }
            let dt = every as i64 * fv_core::world::TICK.0;
            r.step_in(w, books, dt, Clock::Local);
            std::mem::take(&mut r.solid_changed)
        }));
    }

    /// Skips `ms` ahead on the slow clock (gases with the atmosphere at
    /// large, cells kept at their temperatures), in sub-steps no longer than
    /// a day and short enough that no pool loses more than `max_share`.
    pub fn advance(&mut self, sim: &mut Sim, ms: i64) {
        self.tops = None;
        // Ground burnt or dug since the last skip.
        if self.surface { self.adopt_laid_bare(sim); }
        let (mut left, mut owed) = (ms, 0);
        // With no weather given, the sky as it stands is taken for noon's, every day.
        let still = fv_core::rad::daylight_w_m2(&sim.sky) * DAY_OF_NOON / 1_000;
        while left > 0 {
            // A day whose weather is known starts with it: the air, the
            // ground and the body come to that day's temperature. (Not in a
            // valley on two levels yet: there it only rains.)
            let mut span = left;
            let daily = sim.levels.is_none() && self.days.iter().any(|d| d.air.is_some());
            if daily {
                span = left.min(DAY_MS - self.day_ms);
                if self.day_ms == 0 { if let Some((air, humidity, _)) = self.days.front().and_then(|d| d.air) {
                    let sat = fv_core::tables::tables().saturated_at(air);
                    sim.relax_to_weather(air, (sat as i128 * humidity as i128 / 1_000) as i64, DAY_MS);
                } }
            }
            left -= span;
            // In one go: a coarse brick is written back once, not every step.
            sim.edit_kept(|w, books| {
                // Soil with nothing dead on or beside it changes by about 1 % a
                // month: it takes the time in steps of up to a fortnight, the
                // last at the end, so it owes nothing after. (After a fire that
                // is most of a valley's tracked ground.) Through days of their
                // own weather it steps daily: a cold snap counts as one.
                let near = self.fed_soil(w);
                while span > 0 {
                    let mut dt = span.min(self.max_dt()).min(DAY_MS).max(1);
                    // No step runs from one day's weather into the next's.
                    if !self.days.is_empty() { dt = dt.min(DAY_MS - self.day_ms) }
                    span -= dt;
                    let sun = self.days.front().and_then(|d| d.air).map_or(still, |a| a.2 / (DAY_MS / 1_000));
                    self.rain_falls(w, books, dt);
                    owed += dt;
                    let turn = (left == 0 || daily) && span == 0 || owed + dt > LONE_SOIL_MS;
                    if turn { owed = 0 }
                    self.step_all(w, books, dt, Clock::Climate, false, (!turn).then_some(&near), sun);
                }
            });
        }
        if std::mem::take(&mut self.solid_changed) { sim.bodies.dirty = true }
    }

    /// The rain to come, µm a day, from the start of the next
    /// [`Rot::advance`]: it falls on the carcasses under open sky or
    /// trees, day by day as they rot. The plant layer waters the rest of the
    /// ground; with nothing given, none falls. Nothing else changes: the
    /// world keeps its temperature (see [`Rot::weather_ahead`]).
    pub fn rain_ahead(&mut self, um_a_day: impl IntoIterator<Item = i64>) { self.days.extend(um_a_day.into_iter().map(|rain_um| Ahead { rain_um, air: None })) }

    /// The days to come, from the start of the next [`Rot::advance`]: as
    /// [`Rot::rain_ahead`], and each day the air, the ground and everything
    /// lying on it come to that day's mean temperature and humidity
    /// (`Sim::relax_to_weather`), and carcasses under open sky take in its sunlight.
    /// Snow counts as rain: whoever keeps lying snow gives what melts of it as rain, and no snow.
    pub fn weather_ahead(&mut self, days: impl IntoIterator<Item = fv_weather::Day>) {
        self.days.extend(days.into_iter().map(|d| Ahead { rain_um: d.rain_um + d.snow_um, air: Some((Temperature(celsius(0).0 + d.air_mc), d.rel_humidity_permille, d.global_j.clamp(0, MOST_SUN))) }))
    }

    /// How long the days given so far last, ms from the start of the next
    /// [`Rot::advance`].
    pub fn days_last(&self) -> i64 { self.days.len() as i64 * DAY_MS - self.day_ms }

    /// The rain of the next `dt` ms (within one day) on every carcass.
    fn rain_falls(&mut self, w: &mut World, books: &mut Books, dt: i64) {
        let Some(&Ahead { rain_um: um, .. }) = self.days.front() else { return };
        // µm on a cell's face is µg a mm²; the day's shared out by time, so
        // that it adds up to the µg however it's stepped.
        let by = |ms: i64| (um as i128 * FACE_MM2 as i128 * ms as i128 / DAY_MS as i128) as i64;
        let dm = by(self.day_ms + dt) - by(self.day_ms);
        self.day_ms += dt;
        if self.day_ms >= DAY_MS { self.day_ms = 0; self.days.pop_front(); }
        if dm <= 0 { return }
        let tops = self.tops.take().unwrap_or_else(|| {
            let mut tops: std::collections::BTreeMap<(usize, usize), usize> = Default::default();
            for (at, p) in &self.patches {
                if p.kind == Kind::Flesh { let z = tops.entry((at[0], at[1])).or_insert(at[2]); *z = at[2].max(*z) }
            }
            tops.into_iter().map(|((x, y), z)| [x, y, z]).collect()
        });
        for &top in &tops {
            if !book::rain_reaches(w, top) { continue }
            let (took, ground) = book::rain_on(w, books, top, dm);
            self.wetted += took;
            self.watered += ground;
        }
        self.tops = Some(tops);
    }

    /// The soil cells a dead thing rots into: under it (through turf) and
    /// beside that.
    fn fed_soil(&self, w: &World) -> std::collections::HashSet<[usize; 3]> {
        let mut out = std::collections::HashSet::new();
        for (at, p) in &self.patches {
            if p.kind == Kind::Soil || at[2] == 0 { continue }
            let g = book::ground_under(w, [at[0], at[1], at[2] - 1]);
            out.insert(g);
            for (dx, dy) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
                let (x, y) = (g[0] as i64 + dx, g[1] as i64 + dy);
                if x >= 0 && y >= 0 { out.insert([x as usize, y as usize, g[2]]); }
            }
        }
        out
    }

    /// The longest step that keeps every rate's share under `max_share`
    /// at the warmest a decomposer works.
    fn max_dt(&self) -> i64 {
        let p = &self.params;
        let fastest = [p.k_lit_m, p.k_nitrify, p.k_death, p.k_death_bloom, p.k_flesh, p.k_food, p.k_purge].iter().map(|k| k.0).max().unwrap_or(1).max(1);
        // At most 2× the 25 °C rate (35 °C plateau).
        let dt = (p.max_share as i128 * YEAR_MS / (fastest as i128 * 2)).max(1) as i64;
        // A carcass's ammonium is made and lost within the day (mineralised,
        // nitrified, volatilised, leached into the soil below in turn):
        // `flesh_step` keeps day-long and minute-long stepping within ~1 %.
        if self.patches.values().any(|q| q.kind == Kind::Flesh) { dt.min(p.flesh_step) } else { dt }
    }

    /// One step of `dt` ms over every patch.
    pub fn step(&mut self, sim: &mut Sim, dt: i64, clock: Clock) {
        sim.edit_kept(|w, books| self.step_in(w, books, dt, clock));
        if std::mem::take(&mut self.solid_changed) { sim.bodies.dirty = true }
    }

    /// [`Rot::step`] on a world and its books directly (what fv-core's
    /// CPU phase slot hands a phase). On two levels, only inside
    /// `Sim::edit_kept`, which tells it which bricks are coarse (a CPU phase
    /// doesn't run on two levels).
    pub fn step_in(&mut self, w: &mut World, books: &mut Books, dt: i64, clock: Clock) { let sun = Self::sun_now(w, clock); self.step_all(w, books, dt, clock, false, None, sun) }

    /// Brings every quiet patch up to now on `clock`: each takes the time
    /// it is owed, with no further time passing (for a report, a save, or
    /// before reading every cell's labels).
    pub fn catch_up(&mut self, sim: &mut Sim, clock: Clock) {
        sim.edit_kept(|w, books| { let sun = Self::sun_now(w, clock); self.step_all(w, books, 0, clock, true, None, sun) });
        if std::mem::take(&mut self.solid_changed) { sim.bodies.dirty = true }
    }

    /// The sunlight on open ground (W/m²) that a step asked for by itself has for what it
    /// steps on the slow clock: played, what falls now, which is for carcasses in bricks held at
    /// 40 cm (the engine's own light falls on the others); on the slow clock none, as only
    /// [`Rot::advance`] knows the day's.
    fn sun_now(w: &World, clock: Clock) -> i64 { if clock == Clock::Local { w.daylight_w_m2 } else { 0 } }

    /// `sun`: sunlight on open ground, W/m², for carcasses stepped on the slow clock.
    /// `only`: leave out soil that isn't in it this step (it owes the time),
    /// unless it holds protein or urine, whose rot is too fast for long steps.
    fn step_all(&mut self, w: &mut World, books: &mut Books, dt: i64, clock: Clock, all: bool, only: Option<&std::collections::HashSet<[usize; 3]>>, sun: i64) {
        let prm = &self.params;
        let mut tally = Tally::default();
        let step = self.steps;
        if self.ends.len() != 256 { self.ends = vec![0; 256] }
        let prev_end = self.ends[step.wrapping_sub(1) as u8 as usize];
        let now = prev_end + dt;
        self.ends[step as u8 as usize] = now;
        // Whether the last step was on this clock (read before it's set).
        let same_clock = self.last_clock == Some(clock);
        self.last_clock = Some(clock);
        if dt > 0 { self.last_dt = dt }
        let per = self.last_dt.max(1);
        debug_assert!(self.covered.is_some() || self.patches.values().all(|p| p.pool[LIVE] == 0), "living plants, but no word of the ground they cover (`Rot::set_covered`)");
        let (ends, covered) = (&self.ends, &self.covered);
        // Quiet patches (soil, litter, wood) step every `lazy`-th step on
        // the fast clock, each on its own turn (spread by where it is), and
        // take the whole time since they last stepped: as long a step as the
        // slow clock's own accuracy allows (no pool moving more than
        // `max_share` at 35 °C). Flesh and food, and anything short of O₂,
        // step every step. The time each patch is owed is exact, whatever
        // the schedule did, so the books and the rates don't depend on it.
        // Only on the fast clock, and not on the first step after the clock
        // changed (every patch catches up then, so owed time never crosses
        // from one clock's booking to the other's).
        // On two levels, a patch whose brick is coarse (solids kept, no air
        // of its own) goes by the slow clock whatever clock this is: its
        // gases and heat go to the climate. On the fast clock its turn comes
        // brick by brick (writing a brick back costs the same for one cell as
        // for all), and the first step after its brick is refined settles
        // what it is owed from its time away, still on the slow clock. Turns
        // are at most 64 steps apart, so with a quiet patch's own 128 the
        // ring of step ends reaches back far enough.
        let levels = w.kept_edits.is_some() || w.any_skip || !w.index.full;
        let away_every = {
            let (cap, mut m) = (if levels && clock == Clock::Local { self.max_dt() } else { 0 }, 1u64);
            while !all && m < 64 && m as i64 * 2 * dt.max(1) <= cap { m *= 2 }
            m
        };
        let lazy = if (clock == Clock::Local || prm.lazy_on_slow_clock) && same_clock && !all { lazy_every(prm, dt) } else { 1 };
        let mut rates: Vec<(i64, Rates)> = Vec::with_capacity(4);
        // Patches above the soil stepped this step, with the time they
        // took: they exchange N, fluids with the soil under them below.
        let mut due: Vec<([usize; 3], i64, i64, i64, Clock)> = Vec::new();
        let mut flesh_gone = false;
        self.patches.retain(|&at, p| {
            if p.kind == Kind::Soil && p.flags & 1 == 0 && only.is_some_and(|n| !n.contains(&at)) && ends[p.last as usize] < now && protein(p.pool[LIT_M] as i64, p.n[LIT_M] as i64, prm.cn_mic) == 0 && p.urea == 0 && p.alkali == 0 { return true }
            let (mut clock, mut woken) = (clock, false);
            if levels {
                let was = p.flags & AWAY != 0;
                if w.at_10cm(at[0], at[1], at[2]) {
                    if was { p.flags &= !AWAY; clock = Clock::Climate; woken = true }
                } else {
                    if !book::writable(w, at) { p.last = step as u8; return true }
                    p.flags |= AWAY;
                    clock = Clock::Climate;
                    let brick = key(at.map(|v| v / fv_core::world::B));
                    if away_every > 1 && step.wrapping_add(dither(brick, 0, 51) as u64) % away_every != 0 { return true }
                    woken = true;
                }
            }
            let quiet = p.flags & 1 == 0 && !matches!(p.kind, Kind::Flesh | Kind::Food);
            if !woken && quiet && lazy > 1 && (step.wrapping_add(dither(key(at), 0, 50) as u64) % lazy) != 0 { return true }
            let owed = (now - ends[p.last as usize]).max(0);
            let rt = match rates.iter().find(|(d, _)| *d == owed) {
                Some((_, r)) => *r,
                None => { let r = Rates::new(prm, owed); rates.push((owed, r)); r }
            };
            let mut q = p.work();
            let was = q.kind;
            let keep = step_patch(prm, &rt, &mut tally, w, books, at, &mut q, owed, per, clock, step, covered.as_ref().is_some_and(|c| c.contains(&[at[0], at[1]])), sun);
            q.last = step as u8;
            *p = Patch::store(&q);
            if keep && q.kind != Kind::Soil { due.push((at, owed, q.gate, q.n_mid, clock)) }
            flesh_gone |= was == Kind::Flesh && (!keep || q.kind != was);
            keep
        });
        if flesh_gone { self.tops = None }
        // Coats of carcass cells that are gone.
        if !self.coats.is_empty() { let patches = &self.patches; self.coats.retain(|at, _| patches.contains_key(at)) }
        self.exchange(w, books, &due, &mut tally);
        self.slump(w, books, clock);
        self.stir(w, now.div_euclid(STIR_MS) - prev_end.div_euclid(STIR_MS));
        // Fluid the rotted remains no longer hold runs out into the ground.
        for (&at, _) in self.patches.iter().filter(|(_, p)| p.kind == Kind::Flesh) { self.seeped += book::seep(w, at); }
        self.refused += tally.refused;
        self.humified += tally.humified;
        for k in 0..KINDS { self.respired[k] += tally.respired[k]; self.fermented[k] += tally.fermented[k] }
        self.dried += tally.dried;
        self.volatilised += tally.volatilised;
        self.eaten += tally.eaten;
        self.carried += tally.carried;
        self.steps += 1;
    }
}

/// How often soil is stirred ([`Rot::stir`]), ms of rot's own time: a fortnight's
/// worth moves four parts in ten thousand, so it needn't be oftener, and at set
/// times it comes out the same however time is stepped.
const STIR_MS: i64 = 14 * DAY_MS;

impl Rot {
    /// `turns` lots of [`STIR_MS`] of soil being stirred and buried (worms, roots,
    /// frost: `kin::CARRIED_DOWN`): between each two cells of soil one on the other that
    /// rot tracks, organic matter of every kind but the living goes down, and a little
    /// up, mineral matter taking its place. Its nitrogen goes with it; ammonium and
    /// nitrate stay. The soil under the last tracked cell gets none, and leaves that rot to
    /// soil on top of the ground stay there: only cells at least half full are stirred.
    fn stir(&mut self, w: &mut World, turns: i64) {
        if turns <= 0 { return }
        // (In order of place, so a cell's upper neighbour comes straight after it.)
        let mut pairs = Vec::new();
        let mut last: Option<[usize; 3]> = None;
        for (&at, _) in self.patches.iter().filter(|(_, p)| p.kind == Kind::Soil) {
            if last.is_some_and(|l| [l[0], l[1], l[2] + 1] == at) { pairs.push(at) }
            last = Some(at);
        }
        let den = kin::CARRIED_OF as i128 * YEAR_MS;
        for up in pairs {
            let low = [up[0], up[1], up[2] - 1];
            if !book::writable(w, up) || !book::writable(w, low) { continue }
            let (a, b) = (*w.get(up[0], up[1], up[2]), *w.get(low[0], low[1], low[2]));
            // (A wisp of leaf mould lying on the ground isn't a layer of it.)
            let layer = |c: &Cell| c.substance == SOIL && c.solid_mass().0 * 2 >= w.subs[SOIL as usize].full_mass.0;
            if !layer(&a) || !layer(&b) { continue }
            let (mut p, mut q) = (self.patches[&up].work(), self.patches[&low].work());
            reconcile(&mut p, &a, &self.params);
            reconcile(&mut q, &b, &self.params);
            let net = |above: i64, below: i64, flow: u64| {
                let much = (above as i128 * kin::CARRIED_DOWN as i128 - below as i128 * kin::CARRIED_UP as i128) * STIR_MS as i128 * turns as i128;
                let m = kin::round(much.abs(), den, dither(key(up), self.steps, flow)) as i64;
                (if much < 0 { -m } else { m }).clamp(-below.max(0), above.max(0))
            };
            let (mut volatile, inert) = (0, net(a.solid[CHAR].0 - p.rots_char, b.solid[CHAR].0 - q.rots_char, 80));
            for k in 0..LIVE {
                let m = net(p.pool[k], q.pool[k], 81 + k as u64);
                // Never more nitrogen than matter, on either side.
                let n = net(p.n[k], q.n[k], 86 + k as u64).max(p.n[k] - (p.pool[k] - m)).min(q.pool[k] + m - q.n[k]);
                p.pool[k] -= m; q.pool[k] += m;
                p.n[k] -= n; q.n[k] += n;
                volatile += m;
            }
            let char = net(p.rots_char, q.rots_char, 91);
            // (Room for the mineral nitrogen that stays.)
            let mineral = volatile + char + inert;
            if a.solid[MINERAL].0 + mineral < p.mineral_n() || b.solid[MINERAL].0 - mineral < q.mineral_n() { continue }
            if !book::stir(w, up, low, volatile, char + inert) { continue }
            p.rots_char -= char; q.rots_char += char;
            self.patches.insert(up, Patch::store(&p));
            self.patches.insert(low, Patch::store(&q));
        }
    }

    /// Mineral N between each non-soil patch and the soil patch directly
    /// below it: leaching down from wet litter, wood and carcasses (a
    /// carcass's decomposition island: an NH₄ pulse under it, Carter et al.
    /// 2007), and fungi drawing up what the litter's microbes lacked.
    /// A carcass slumps as it rots: a flesh cell that has lost more than
    /// `slump_below` of its solid settles into the flesh cell under it, as
    /// much as that cell has room for, so the remains flatten height first
    /// and then spread no further than they lie (book::settle). Labels move
    /// in the same proportion; an emptied cell's patch is dropped.
    fn slump(&mut self, w: &mut World, books: &mut Books, clock: Clock) {
        let keys: Vec<[usize; 3]> = self.patches.iter().filter(|(k, p)| p.kind == Kind::Flesh && k[2] > 0).map(|(k, _)| *k).collect();
        for at in keys {
            let below = [at[0], at[1], at[2] - 1];
            let Some(bp) = self.patches.get(&below) else { continue };
            if bp.kind != Kind::Flesh { continue }
            let (c, b) = (*w.get(at[0], at[1], at[2]), *w.get(below[0], below[1], below[2]));
            let full = w.subs[c.substance as usize].full_mass.0;
            if full <= 0 || c.solid_mass().0 * 1_000 > full * self.params.slump_below { continue }
            let room = (full - b.solid_mass().0).max(0);
            let have = c.solid_mass().0;
            if room <= 0 || have <= 0 { continue }
            let (num, den) = if room >= have { (1, 1) } else { (room, have) };
            // A coarse brick's cells have no air to take heat or fluid.
            let clock = if w.at_10cm(at[0], at[1], at[2]) && w.at_10cm(below[0], below[1], below[2]) { clock } else { Clock::Climate };
            if !book::settle(w, books, at, below, num, den, clock) { continue }
            self.settled += 1;
            // Labels: the moved share goes down with the matter.
            let mut p = self.patches[&at].work();
            let mut q = self.patches[&below].work();
            let share = |v: i64| if num >= den { v } else { (v as i128 * num as i128 / den as i128) as i64 };
            for k in 0..POOLS {
                let (m, n) = (share(p.pool[k]), share(p.n[k]));
                p.pool[k] -= m; q.pool[k] += m;
                p.n[k] -= n; q.n[k] += n;
            }
            let (a4, a3) = (share(p.nh4), share(p.no3));
            p.nh4 -= a4; q.nh4 += a4;
            p.no3 -= a3; q.no3 += a3;
            q.start += share(p.start);
            p.start -= share(p.start);
            // Rounding per pool can leave a few µg between labels and matter.
            reconcile(&mut q, w.get(below[0], below[1], below[2]), &self.params);
            reconcile(&mut p, w.get(at[0], at[1], at[2]), &self.params);
            look(w, books, below, &q, clock);
            self.patches.insert(below, Patch::store(&q));
            // The coat goes down with the remains, where the cell below has none.
            if let Some(&coat) = self.coats.get(&at) { self.coats.entry(below).or_insert(coat); }
            if w.get(at[0], at[1], at[2]).substance == NONE {
                self.patches.remove(&at);
                self.tops = None;
                self.coats.remove(&at);
                self.solid_changed = true;
            } else {
                self.patches.insert(at, Patch::store(&p));
            }
        }
    }

    fn exchange(&mut self, w: &mut World, books: &mut Books, due: &[([usize; 3], i64, i64, i64, Clock)], tally: &mut Tally) {
        let prm = &self.params;
        for &(at, dt, gate, n_mid, clock) in due {
            let leach = Rate::of(prm.k_leach, dt);
            let purge_rate = Rate::of(prm.k_purge, dt);
            if at[2] == 0 { continue }
            let mut below = [at[0], at[1], at[2] - 1];
            // A carcass lying on turf or leaves drains through them.
            if self.patches[&at].kind == Kind::Flesh { below = book::ground_under(w, below) }
            if !book::writable(w, below) { continue }
            let Some(soil) = self.patches.get(&below) else { continue };
            if soil.kind != Kind::Soil { continue }
            let soil_n = soil.nh4 as i64 + soil.no3 as i64;
            let mut p = self.patches[&at].work();
            let c = *w.get(at[0], at[1], at[2]);
            // Standing grass: water held in live blades doesn't percolate.
            let wet = match p.kind { Kind::Wood => kin::f_wood_moisture(&c), Kind::Litter => kin::f_litter_moisture(&dead_view(&c, &p, &w.subs)), _ => ONE };
            // Drains the step's mean mineral N (`step_patch`), not the step-end pool.
            let down = decay_at(n_mid.clamp(0, p.nh4 + p.no3), leach, wet, dither(key(at), self.steps, 5));
            let up = (p.n_short as i128 * prm.draw_up as i128 / 1_000).min(soil_n as i128 / 10) as i64;
            let mut side = 0;
            // A carcass's purge fluids drain into the soil as it rots (the
            // cadaver decomposition island: organic matter and N, Carter et
            // al. 2007), as labile litter with its own N.
            if p.kind == Kind::Flesh {
                // The step's own averaged gate (`step_patch`), not the step-end count's.
                let purge = decay_at(p.pool[LIT_M], purge_rate, gate, dither(key(at), self.steps, 11));
                // The fluid spreads sideways as it soaks in: the island is
                // wider than the body (Carter et al. 2007). Each side
                // takes 1/8 and the rest goes straight down (half with four
                // soil sides).
                let spread = self.spread(below);
                let sides = side_shares(purge, spread.len(), key(at), self.steps, 40);
                let mut left = purge;
                for (i, &to) in spread.iter().chain(std::iter::once(&below)).enumerate() {
                    let share = if to == below { left } else { sides[i] };
                    let share = share.min(left).min(p.pool[LIT_M]);
                    if share <= 0 || !book::move_organic(w, at, to, share) { continue }
                    left -= share;
                    let n = if p.pool[LIT_M] > 0 { kin::round(share as i128 * p.n[LIT_M] as i128, p.pool[LIT_M] as i128, dither(key(at), self.steps, 50 + i as u64)) as i64 } else { 0 };
                    p.pool[LIT_M] -= share;
                    p.n[LIT_M] -= n;
                    let mut s = self.patches[&to].work();
                    s.pool[LIT_M] += share;
                    s.n[LIT_M] += n;
                    self.patches.insert(to, Patch::store(&s));
                }
                // Mineral N leached from the body spreads the same way.
                let down_net = down - up;
                if down_net > 0 {
                    let sides = side_shares(down_net, spread.len(), key(at), self.steps, 60);
                    for (i, &to) in spread.iter().enumerate() {
                        let share = sides[i].min(p.nh4 + p.no3);
                        if share <= 0 || !book::move_mineral(w, books, at, to, share, clock) { continue }
                        move_n(&mut p, -share);
                        let mut s = self.patches[&to].work();
                        move_n(&mut s, share);
                        self.patches.insert(to, Patch::store(&s));
                        side += share;
                    }
                }
            }
            let net = down - up - side;
            if net == 0 { self.patches.insert(at, Patch::store(&p)); continue }
            if !book::move_mineral(w, books, at, below, net, clock) { tally.refused += 1; self.patches.insert(at, Patch::store(&p)); continue }
            // Labels: down takes nitrate first (it moves with water), up
            // arrives as ammonium.
            move_n(&mut p, -net);
            if up > 0 { p.n_short = 0 }
            self.patches.insert(at, Patch::store(&p));
            let mut s = self.patches[&below].work();
            move_n(&mut s, net);
            self.patches.insert(below, Patch::store(&s));
        }
    }
}

/// The longest step soil with nothing dead on or beside it takes on a skip.
const LONE_SOIL_MS: i64 = 14 * DAY_MS;

/// The pile of a carcass's coat on the fur cover (a short deer-like coat).
const COAT_PILE: u8 = 40;

/// Each side cell under a carcass takes 1/8 of what drains from it.
const SPREAD_DEN: i128 = 8;

/// Splits `total` for `n` side cells, 1/8 each: the sides' sum is coin
/// rounded once (never more than `total`), and the odd units go round the
/// sides from a coin-chosen start, so no side is favoured and the expected
/// shares don't depend on the step.
fn side_shares(total: i64, n: usize, cell: u64, step: u64, flow: u64) -> [i64; 4] {
    let mut out = [0; 4];
    if n == 0 || total <= 0 { return out }
    let sum = (kin::round(total as i128 * n as i128, SPREAD_DEN, dither(cell, step, flow)) as i64).min(total);
    let (base, odd) = (sum / n as i64, (sum % n as i64) as usize);
    let start = dither(cell, step, flow + 1) as usize % n;
    for (i, o) in out.iter_mut().enumerate().take(n) { *o = base + ((i + n - start) % n < odd) as i64 }
    out
}

impl Rot {
    /// The soil cells beside `below` (same layer, four sides) that a
    /// carcass's fluids can spread into.
    fn spread(&self, below: [usize; 3]) -> Vec<[usize; 3]> {
        let [x, y, z] = below;
        let mut out = Vec::with_capacity(4);
        for (dx, dy) in [(-1i64, 0i64), (1, 0), (0, -1), (0, 1)] {
            let (nx, ny) = (x as i64 + dx, y as i64 + dy);
            if nx < 0 || ny < 0 { continue }
            let to = [nx as usize, ny as usize, z];
            if self.patches.get(&to).is_some_and(|q| q.kind == Kind::Soil) { out.push(to) }
        }
        out
    }
}

/// Adds (positive) or removes (negative) mineral N labels: removals take
/// nitrate first, additions arrive as ammonium.
fn move_n(p: &mut Work, d: i64) {
    if d >= 0 { p.nh4 += d; return }
    let take = -d;
    let a = take.min(p.no3);
    p.no3 -= a;
    p.nh4 -= take - a;
}

#[derive(Default)]
struct Tally { refused: u64, humified: u64, respired: [i64; KINDS], fermented: [i64; KINDS], dried: i64, volatilised: i64, eaten: i64, carried: i64 }

/// Every rate over one step, worked out once (see [`kin::Rate`]).
#[derive(Copy, Clone)]
struct Rates { lit_m: Rate, lit_s: Rate, wood: Rate, som: Rate, death: Rate, death_bloom: Rate, flesh: Rate, fat: Rate, food: Rate, nitrify: Rate, leach: Rate, nh3_flesh: Rate, nh3_soil: Rate }

impl Rates {
    fn new(p: &Params, dt: i64) -> Rates {
        let r = |k| Rate::of(k, dt);
        Rates { lit_m: r(p.k_lit_m), lit_s: r(p.k_lit_s), wood: r(p.k_wood), som: r(p.k_som), death: r(p.k_death), death_bloom: r(p.k_death_bloom), flesh: r(p.k_flesh), fat: r(p.k_fat), food: r(p.k_food), nitrify: r(p.k_nitrify), leach: r(p.k_leach), nh3_flesh: r(p.k_nh3_flesh), nh3_soil: r(p.k_nh3_soil) }
    }
}

/// Urea to its nitrogen, by mass, ‰ (60.06 / 28.01). `fv_body::urine` has its
/// own `UREA_OF_N`: change both together, or nitrogen goes missing between them.
const UREA_OF_N: i128 = 2_144;

/// Water in a grown maggot, ‰ of its dry mass: 218.7 g in 322.2 g of them,
/// 68 % (Barton et al. 2019). It is the carcass's, and leaves with them.
const LARVAE_WATER: i64 = 2_125;

/// What fat mixed into flesh weighs, ‰ of the flesh that stands for it there (fv-body's
/// `die::mixed`): 15.6 MJ a kg to 39.15 (`subs::fat`).
const MIXED_FAT_WEIGHS: i128 = 398;

/// The blowfly larvae stand-in ([`Params::insects`]) on one flesh patch:
/// advances their clock and has them eat and respire soft tissue.
#[allow(clippy::too_many_arguments)]
fn larvae(prm: &Params, tally: &mut Tally, w: &mut World, books: &mut Books, at: [usize; 3], p: &mut Work, t: Temperature, dt: i64, per: i64, clock: Clock, coin_b: u32) {
    // Eggs: laid once the air is 10 °C or more, where Calliphora vicina
    // still lays (Ody, Bulling & Barnes 2017; by day; a day is within a
    // slow step, and the fast clock catches the first warm step).
    // The larvae's temperature: the air's at least (a wet carcass's surface
    // runs cooler than the air by evaporation, but a feeding maggot mass
    // heats itself 10 °C or more above it: Turner & Howard 1992).
    let air = w.ambient;
    let t = Temperature(t.0.max(air.0));
    // How wet it is for them: all they can eat while it is as wet as they
    // left it to the beetles, none once it is the beetles'.
    let wet = ONE - beetles_dry(w.get(at[0], at[1], at[2]), p, &w.subs);
    if maggots::all_gone(p.larvae) {
        if wet == 0 { p.dried = true }
        // Dried and wetted again, as 10 mm of rain does: the next flies' to
        // lay on. (What they can eat still goes by how wet it stays.)
        if !p.dried || wet == 0 || air.0 < celsius(maggots::LAID_FROM).0 { return }
        (p.larvae, p.dried, p.later) = (0, false, true);
    }
    if p.larvae == 0 {
        // Laid at the start of the first step the air is warm enough;
        // their clock runs from there (so a long step loses none of it).
        // Not on leather: flies are reported to pass over dried bodies, and
        // one mummified through a winter was first laid on after the spring
        // rains (README). How dry is too dry is [U]: as for the beetles.
        if wet == 0 || air.0 < celsius(maggots::LAID_FROM).0 { return }
        p.larvae = 1;
    }
    // Their clock, exact to 1/32 768 of a degree-day. Heat that kills them, a cooking fire's
    // say, leaves the body to the next flies once it is cool enough to lay on.
    let l0 = p.larvae;
    let Some(l1) = maggots::grown(l0, t, dt, coin_b.rotate_left(16)) else { p.larvae = 0; return };
    p.larvae = l1;
    // Feeding: a hump in their clock: its exact mean over the step's span of
    // the clock (so long and short steps eat alike), and by how warm it is, unless it is
    // too hot for them.
    if l1 == l0 { return }
    let fed = maggots::feeding(l0, l1, t);
    let soft = p.pool[LIT_M] + p.pool[LIT_S] + p.pool[MIC];
    if soft <= 0 || fed == 0 || wet == 0 { return }
    // Fat mixed in lies there as 2.5 times as much flesh, which holds its energy: they
    // eat, and grow by, what it really weighs. (So one batch of eggs, a weight, is that much
    // more of what lies there; a brood that is a share of the body is a share of it anyhow.)
    let fat = mixed_fat(w.get(at[0], at[1], at[2]), p, &w.subs);
    let real = (soft - fat + (fat as i128 * MIXED_FAT_WEIGHS / 1_000) as i64).max(1);
    let clutch = (CLUTCH as i128 * soft as i128 / real as i128) as i64;
    let mut want = (p.start.max(clutch) as i128 * prm.larvae_rate as i128 * fed as i128 * dt as i128 / (1_000 * ONE as i128 * ONE as i128 * DAY_MS as i128)) as i64;
    // Any brood eats less the nearer its flesh is to leather, the first one
    // on a mummified body that rain has wetted included: the flesh inside,
    // where they feed, not the skin that dries over them.
    let wet = ONE - dry_enough(hide::moisture_inside_beside(w, at, mixed_fat(w.get(at[0], at[1], at[2]), p, &w.subs)));
    want = (want as i128 * wet as i128 / ONE as i128) as i64;
    if p.later { want = want * prm.later_brood / 1_000 }
    let water = (LARVAE_WATER as i128 * real as i128 / soft as i128) as i64;
    eat(tally, w, books, at, p, want.min(soft), water, dt, per, clock, coin_b);
}

/// Insects eat `most` µg of a carcass patch's soft tissue, as far as the O₂
/// here lets them respire it: a third leaves as insects, the rest is
/// respired, its N left as ammonium.
#[allow(clippy::too_many_arguments)]
fn eat(tally: &mut Tally, w: &mut World, books: &mut Books, at: [usize; 3], p: &mut Work, most: i64, water: i64, dt: i64, per: i64, clock: Clock, coin_b: u32) {
    let mut eat = most;
    if clock == Clock::Local {
        let c = w.get(at[0], at[1], at[2]);
        // The O₂ here, as if topped up over the time owed (as the microbes'
        // step allows).
        eat = eat.min((book::respirable(c.gas[Gas::Oxygen as usize].0, book::balance(&w.subs[c.substance as usize])) as i128 * dt as i128 / per.max(1) as i128) as i64);
    }
    if eat <= 0 { return }
    // From the microbes and fast litter first, then the rest, each pool's
    // N with it (rounded by the coin); the N is excreted as ammonium. Fat mixed into
    // flesh goes with every mouthful of it, not last.
    let fat = mixed_fat(w.get(at[0], at[1], at[2]), p, &w.subs);
    let mut d = [0i64; POOLS];
    let mut n = [0i64; POOLS];
    let mut left = eat;
    for (j, k) in [MIC, LIT_M, LIT_S].into_iter().enumerate() {
        let take = if k == LIT_M && fat > 0 { (left as i128 * p.pool[k] as i128 / (p.pool[k] + fat).max(1) as i128) as i64 } else { left }.min(p.pool[k]);
        if take == 0 { continue }
        d[k] = take;
        n[k] = kin::round(take as i128 * p.n[k] as i128, p.pool[k].max(1) as i128, coin_b.rotate_left(j as u32 * 8)) as i64;
        left -= take;
    }
    let eaten = eat - left;
    let n_in: i64 = n.iter().sum();
    // A third of what they eat (dry) becomes larvae, which leave the
    // carcass when they're done, carrying N at a larva's C:N of ~5 (Diptera
    // larvae: ~10 % N dry): that matter leaves the world here, as a command
    // (`book::take_matter`), the larvae being outside the cells. The rest
    // they respire, excreting its N as ammonium.
    let body = eaten / 3;
    let body_n = (body / 10).min(n_in);
    let n_out = n_in - body_n;
    let ch = Change { respired: eaten - body - n_out, fermented: 0, mineralised: n_out, coin: coin_b };
    if ch.respired < 0 { tally.refused += 1; return }
    // The respiring first (it can refuse; taking the larvae away can't,
    // once it has gone through), so a refusal leaves everything as it was.
    if book::edit(w, books, at, ch, clock).is_none() { tally.refused += 1; return }
    // (With the water they are made of, or what there is of it.)
    let (gone, wet) = book::take_wet(w, books, at, body, 0, body * water / 1_000);
    tally.carried += wet;
    debug_assert_eq!(gone, body, "the larvae leave with what they built");
    for k in [MIC, LIT_M, LIT_S] { p.pool[k] -= d[k]; p.n[k] -= n[k] }
    p.nh4 += n_out;
    tally.respired[Kind::Flesh as usize] += ch.respired;
    tally.eaten += eaten;
}

/// How dry a carcass must be for the beetles, g of water a kg dry [U]: all
/// they can eat at 400 or less, nothing at 800 (that is the larvae's).
const BEETLES_DRY: (i64, i64) = (400, 800);
/// The coldest they feed, m°C [U]: an estimate. The tropical hide beetle no
/// longer breeds at 15 °C (Richardson & Goff 2001); those of temperate lands
/// stand more cold.
const BEETLES_COLD: i64 = 10_000;

/// How far a carcass cell is the beetles' (Q16): all dry, none still wet.
fn beetles_dry(c: &Cell, p: &Work, subs: &[Substance]) -> i64 { dry_enough(spoil::moisture_beside(c, mixed_fat(c, p, subs), subs)) }

/// The fat mixed into a cell of flesh, µg: rot's own count of it, which is exact however
/// much of the lean has gone ([`hide::fat_in`] can't be).
fn mixed_fat(c: &Cell, p: &Work, subs: &[Substance]) -> i64 { if p.kind == Kind::Flesh && !subs::is_fat(subs, c.substance) { p.pool[LIT_S] } else { 0 } }
fn dry_enough(moisture: i64) -> i64 { ((BEETLES_DRY.1 - moisture.min(BEETLES_DRY.1)) * ONE / (BEETLES_DRY.1 - BEETLES_DRY.0)).clamp(0, ONE) }

/// The larder-beetle stand-in ([`Params::insects`]) on one carcass patch:
/// they eat dried soft tissue, never bone. The same shares as the larvae: a
/// third leaves as beetles, the rest is respired, its N left as ammonium.
#[allow(clippy::too_many_arguments)]
fn beetles(prm: &Params, tally: &mut Tally, w: &mut World, books: &mut Books, at: [usize; 3], p: &mut Work, dt: i64, per: i64, clock: Clock, coin_b: u32) {
    let c = *w.get(at[0], at[1], at[2]);
    // Dried is what matters, not spoiled: one that dried before it could
    // spoil is theirs too.
    let dry = beetles_dry(&c, p, &w.subs);
    // Under hide and in among the bones, at the air's warmth or the body's.
    let t = mean_solid_temperature(&c, &w.subs).0.max(w.ambient.0) - celsius(0).0;
    let warm = (t - BEETLES_COLD).clamp(0, 25_000);
    let soft = p.pool[LIT_M] + p.pool[LIT_S] + p.pool[MIC];
    if dry == 0 || warm == 0 || soft <= 0 { return }
    let den = 1_000 * ONE as i128 * 15_000 * DAY_MS as i128;
    let want = kin::round(p.start as i128 * prm.beetle_rate as i128 * dry as i128 * warm as i128 * dt as i128, den, coin_b.rotate_left(5)) as i64;
    // (Beetles find next to no water in what they eat, and make their own.)
    eat(tally, w, books, at, p, want.min(soft), 0, dt, per, clock, coin_b);
}

/// How many fast-clock steps a quiet patch may let pass between its own
/// steps: a power of two up to `lazy_max` (at most 128, so the 256-step
/// ring of step end times always reaches back far enough), with the owed time no longer than the
/// slow clock's own sub-step for the quiet kinds (no pool moving more than
/// `max_share` at 35 °C).
fn lazy_every(p: &Params, dt: i64) -> u64 {
    let fastest = [p.k_lit_m, p.k_lit_s, p.k_wood, p.k_som, p.k_nitrify, p.k_leach, p.k_death].iter().map(|k| k.0).max().unwrap_or(1).max(1);
    let cap = (p.max_share as i128 * YEAR_MS / (fastest as i128 * 2)).max(1) as i64;
    let mut m = 1u64;
    while m < p.lazy_max.min(128) && (m as i64 * 2) * dt.max(1) <= cap { m *= 2 }
    m
}

/// A carcass's cell darkens as it dries to leather or its soft tissue goes,
/// and is bone once nearly all has: the same matter, another look. Worked
/// out afresh each time, so bone that remains slump onto is dark again; only
/// fresh flesh's look never comes back.
fn look(w: &mut World, books: &mut Books, at: [usize; 3], p: &Work, clock: Clock) {
    if p.kind != Kind::Flesh || p.start <= 0 { return }
    let c = *w.get(at[0], at[1], at[2]);
    if !subs::is_tissue(&w.subs, c.substance) { return }
    // Fresh until it spoils, or dries right out before it can.
    if p.load < spoil::FLESH.spoiled && beetles_dry(&c, p, &w.subs) < ONE { return }
    let left = (c.solid[VOLATILE].0 as i128 * 1_000 / p.start as i128) as i64;
    // Fat darkens as it goes, with no hide to turn to leather and no bone.
    if subs::is_fat(&w.subs, c.substance) {
        if left >= spoil::DARK_BELOW { return }
        if let Some(to) = subs::id_of(&w.subs, subs::OLD_FAT_NAME) { if to != c.substance { book::convert(w, books, at, to, clock); } }
        return
    }
    let dry = spoil::moisture_beside(&c, mixed_fat(&c, p, &w.subs), &w.subs) <= spoil::LEATHER_BELOW;
    let fresh = w.subs[c.substance as usize].name == subs::FLESH_NAME;
    let name = if left < spoil::BONE_BELOW { subs::BONE_NAME } else if !fresh || dry || left < spoil::DARK_BELOW { subs::REMAINS_NAME } else { return };
    if let Some(to) = subs::id_of(&w.subs, name) { if to != c.substance { book::convert(w, books, at, to, clock); } }
}

/// Fat of which less than this is left, ‰ of what it was, is gone: what remains is its
/// fibres and minerals [own].
const FAT_GONE: i64 = 10;

/// The last of a cell of fat rots away, and what it leaves, its fibres' char and its
/// minerals, a fiftieth of it, is soil where it lies, as old litter becomes. (Fat holds
/// 2.5 times soil's energy a gram, so none may be left in it.) Returns whether it went: on
/// the fast clock only as much as the air there feeds at once, so until there is that
/// little it rots on as before.
#[allow(clippy::too_many_arguments)]
fn last_of_fat(tally: &mut Tally, w: &mut World, books: &mut Books, at: [usize; 3], p: &mut Work, dt: i64, per: i64, clock: Clock, coin: u32) -> bool {
    let c = *w.get(at[0], at[1], at[2]);
    let n: i64 = p.n.iter().sum();
    let mut respired = p.organic() - n;
    if clock == Clock::Local {
        let can = (book::respirable(c.gas[Gas::Oxygen as usize].0, book::balance(&w.subs[c.substance as usize])) as i128 * dt as i128 / per.max(1) as i128) as i64;
        if respired > can { return false }
    }
    if respired < 0 { respired = 0 }
    let ch = Change { respired, fermented: 0, mineralised: p.organic() - respired, coin };
    if p.organic() > 0 {
        if book::edit(w, books, at, ch, clock).is_none() { return false }
        tally.respired[Kind::Flesh as usize] += respired;
        p.nh4 += ch.mineralised;
        (p.pool, p.n) = ([0; POOLS], [0; POOLS]);
    }
    if book::convert(w, books, at, SOIL, clock) {
        tally.humified += 1;
        *p = Work { kind: Kind::Soil, start: 0, load: 0, mould: 0, larvae: 0, dried: false, later: false, eager: false, live_target: 0, ..*p };
    }
    true
}

/// The share of a step (Q16) a carcass's skin is still whole. The skin slips
/// when the count reaches spoiled: on a long step that may be partway
/// through, so it dries at the blend for the share of the step before (from
/// the count's growth at this step's temperature and wetness), not as if
/// intact all day.
fn skin_share(p: &Work, c: &Cell, subs: &[Substance], dt: i64) -> i64 {
    if p.kind != Kind::Flesh { return 0 }
    let fw = spoil::f_water(spoil::FLESH, c, mixed_fat(c, p, subs), subs);
    spoil::share_before(spoil::FLESH, p.load, spoil::FLESH.spoiled, mean_solid_temperature(c, subs), fw, dt)
}

/// Steps one patch over `dt` (the time it is owed; `per` is this step's own
/// length). Returns whether it is still worth tracking.
#[allow(clippy::too_many_arguments)]
fn step_patch(prm: &Params, rt: &Rates, tally: &mut Tally, w: &mut World, books: &mut Books, at: [usize; 3], p: &mut Work, dt: i64, per: i64, clock: Clock, step: u64, covered: bool, sun: i64) -> bool {
    {
        // A carcass or food dries on the slow clock. Tick by tick the engine
        // dries it itself, a carcass by the same rule (`fv_core::hide`), rot or
        // no rot; all it needs to be told is when the skin has slipped (below).
        let drying = match p.kind { Kind::Flesh => true, Kind::Food => prm.food_drying, _ => false };
        if drying && clock == Clock::Climate {
            let c = *w.get(at[0], at[1], at[2]);
            let skin = skin_share(p, &c, &w.subs, dt);
            // Evaporative cooling and the air warming it back (lead's
            // ruling, 22 Dec): a wet carcass settles a little cooler than the
            // air. Evaporation falls as the surface cools, so the two are
            // stepped together in sub-steps short enough to follow that
            // feedback (x·(1 + s) ≤ 1 with s ≤ 5, the slope of evaporative
            // cooling against the air's warming), whatever the step length.
            let faces = hide::open_faces(w, at);
            let own = hide::own_skin(w, at);
            let cap = c.solid_capacity(&w.subs).0.max(1) as i128;
            let x = dt as i128 * 5 * fv_core::substance::FACE_MM2 as i128 * faces as i128 / cap; // dt/τ
            let n = (x * 6 + 1).clamp(1, 64) as i64;
            let mut done = 0;
            for k in 0..n {
                let sub = dt * (k + 1) / n - done;
                done += sub;
                let c = *w.get(at[0], at[1], at[2]);
                let dm = hide::water_lost(w, at, skin, sub, prm.max_share);
                let t0 = c.solid_temperature(&w.subs);
                let latent = if dm > 0 { book::dry_off(w, books, at, dm).map(|l| { tally.dried += dm; l }).unwrap_or(0) } else { 0 };
                let sun = if p.kind == Kind::Flesh { book::sun_on(w, at, own.0, sun, sub) } else { 0 };
                book::rewarm(w, books, at, faces * own.0, sub, t0, latent, sun);
            }
        }
        // One buried in wet ground takes up water from it, on either clock.
        if p.kind == Kind::Flesh { book::soak_up(w, at, dt); }
        let c = *w.get(at[0], at[1], at[2]);
        if c.solid[VOLATILE].0 <= 0 && p.nh4 + p.no3 + p.urea <= 0 { return false }
        reconcile(p, &c, &prm);
        if subs::is_fat(&w.subs, c.substance) && c.solid[VOLATILE].0 * 1_000 < p.start * FAT_GONE && last_of_fat(tally, w, books, at, p, dt, per, clock, dither(key(at), step, 60)) { return true }
        let n_start = p.nh4 + p.no3;
        p.n_mid = n_start;
        let subs = &w.subs;

        // Modifiers.
        let t = mean_solid_temperature(&c, subs);
        let ft = f_temp(t);
        // Standing grass: the live share holds its own water (WO25's
        // 1 200 ‰), so the dead share's wetness is what's left over it.
        let dead = if p.kind == Kind::Litter && p.pool[LIVE] > 0 { dead_view(&c, p, subs) } else { c };
        let fw = match p.kind {
            Kind::Wood => f_wood_moisture(&c),
            Kind::Litter => f_litter_moisture(&dead),
            Kind::Soil => f_wet(wfps(&c, subs)),
            Kind::Flesh | Kind::Food => spoil::f_water(spoil::guild(p.kind), &c, mixed_fat(&c, p, subs), subs),
        };
        // Visible mould on wood and litter (VTT index): from the surface's
        // own temperature and wetness, whatever the decay is doing.
        if matches!(p.kind, Kind::Wood | Kind::Litter) {
            p.mould = mould::step(p.mould, t, mould::moisture(&dead), dt, dither(key(at), step, 6));
        }
        // Flesh and food: the spoilage organisms grow first (their count is
        // a label, not mass), and the matter rots as they bloom.
        let mut gate = ONE;
        if matches!(p.kind, Kind::Flesh | Kind::Food) {
            let g = spoil::guild(p.kind);
            let load0 = p.load;
            p.load = spoil::grow(g, p.load, t, fw, dt, dither(key(at), step, 7));
            // The gate averaged over the step's growth, not the step-end
            // count (see `spoil::bloom_over`).
            gate = spoil::bloom_over(g, load0, p.load);
            // What drains out is fluid: all of the gate while the tissue is
            // as wet as fresh flesh, none once it has dried to leather.
            p.gate = mul(gate, (fw * 9 / 8).min(ONE));
            // Food: once mould is visible, its colonies spread outward
            // (`mould` holds their radius in 0.1 mm).
            if p.kind == Kind::Food && p.load >= g.spoiled {
                if p.mould == 0 { p.mould = spoil::FIRST_SPOT }
                p.mould = spoil::spread(p.mould, t, fw, dt, dither(key(at), step, 8));
            }
        }
        if p.kind == Kind::Flesh && p.load >= spoil::FLESH.spoiled && !c.slipped && book::writable(w, at) {
            let c = Cell { slipped: true, ..*w.get(at[0], at[1], at[2]) };
            w.set(at[0], at[1], at[2], c);
        }
        let subs = &w.subs;
        // Oxygen: on the fast clock, the aerobic share runs at the O₂ the
        // cell has; what lacks O₂ ferments at `anaerobic` of the rate.
        let fo = if clock == Clock::Local { f_oxygen(&c, subs) } else { ONE };
        let an = if clock == Clock::Local && book::ferments(&subs[c.substance as usize]) { mul(prm.anaerobic, ONE - fo) } else { 0 };
        let over = if p.kind == Kind::Soil && (prm.by_depth || p.alkali + p.urea > 0) { soil_over(w, at) } else { 0 };
        let deep = if p.kind == Kind::Soil && prm.by_depth { depth_share(over) } else { ONE };
        let env = mul(mul(mul(ft, fw), deep), fo + an);
        // Humus and dead microbes go by RothC's own curves, as their rates do;
        // on flesh and food, microbes bloom and die by the others.
        let env_humus = if matches!(p.kind, Kind::Flesh | Kind::Food) { env } else {
            let (fw, under) = if p.kind == Kind::Soil { (kin::f_wet_humus(wfps(&c, subs)), if covered { kin::UNDER_PLANTS } else { ONE }) } else { (fw, ONE) };
            mul(mul(mul(mul(kin::f_temp_humus(t), fw), deep), under), fo + an)
        };
        let aer_share = if fo + an > 0 { fo * ONE / (fo + an) } else { 0 };
        if env <= 0 {
            // Too dry for microbes: the beetles' turn (and any maggots grow
            // up and go).
            if p.kind == Kind::Flesh && prm.insects { larvae(prm, tally, w, books, at, p, t, dt, per, clock, dither(key(at), step, 37)) }
            if p.kind == Kind::Flesh && prm.insects { beetles(prm, tally, w, books, at, p, dt, per, clock, dither(key(at), step, 38)) }
            p.eager = false; look(w, books, at, p, clock);
            return true
        }
        // Colonisation (humus in soil is always colonised).
        let lit = p.litter().max(1);
        // Biomass-saturated decay, D = k·S·B/(B + K_B) with K_B a share of
        // the substrate (reverse Michaelis–Menten; decomposition note §8):
        // a thinly colonised substrate starts slowly, an established one
        // decays at k.
        let kb = (lit * prm.mic_half / 1_000).max(1);
        let sat = p.pool[MIC] * ONE / (p.pool[MIC] + kb);
        let f_lit = match p.kind {
            Kind::Soil => env,
            Kind::Flesh | Kind::Food => mul(env, gate),
            // Grass stands live and dead in one cell: the plant layer says
            // how much is alive (`set_live`, held in the live pool, which
            // never decays); until it has, a guess from its water.
            Kind::Litter if c.substance == GRASS && !p.reported => mul(mul(env, sat), dead_share(&c)),
            _ => mul(env, sat),
        };

        let k_s = if p.kind == Kind::Wood { rt.wood } else if p.kind == Kind::Flesh { rt.fat } else { rt.lit_s };
        let k_m = match p.kind { Kind::Flesh => rt.flesh, Kind::Food => rt.food, _ => rt.lit_m };
        let dk = key(at);
        let mut d = [0i64; POOLS];
        // In soil and litter, protein (lost blood) goes at flesh's rate,
        // and less by how warm it is (`kin::f_temp_protein`); what
        // is no richer in nitrogen than dead microbes, at the litter's.
        let soft = if matches!(p.kind, Kind::Soil | Kind::Litter) { protein(p.pool[LIT_M], p.n[LIT_M], prm.cn_mic) } else { 0 };
        d[LIT_M] = decay_at(p.pool[LIT_M] - soft, k_m, f_lit, dither(dk, step, 0));
        let mut d_soft = if soft > 0 { decay_at(soft, rt.flesh, (f_lit as i128 * kin::f_temp_protein(t) as i128 / ft as i128) as i64, dither(dk, step, 41)) } else { 0 };
        d[LIT_M] += d_soft;
        d[LIT_S] = decay_at(p.pool[LIT_S], k_s, f_lit, dither(dk, step, 1));
        d[SOM] = decay_at(p.pool[SOM], rt.som, env_humus, dither(dk, step, 2));
        let k_d = if matches!(p.kind, Kind::Flesh | Kind::Food) { rt.death_bloom } else { rt.death };
        let mut death = decay_at(p.pool[MIC], k_d, env_humus, dither(dk, step, 3));
        let plants = !matches!(p.kind, Kind::Flesh | Kind::Food);
        // (What becomes microbes again never died.)
        let gone = prm.death_to_som + prm.death_breathed;
        if plants { death = kin::round((death * gone) as i128, 1_000, dither(dk, step, 43)) as i64 }
        let burnt = |death: i64| if plants { death - kin::round((death * prm.death_to_som) as i128, gone.max(1) as i128, dither(dk, step, 33)) as i64 } else { 0 };

        // N in what decays, at each pool's own C:N.
        // dm·n fits i64 for pools under ~3 kg (a hardware divide); larger in i128.
        // Every split below is rounded by the seeded coin, not floored: with
        // small steps (the fast clock) the amounts are a few µg, and flooring
        // starved the microbes (lead's equivalence gate, 22 Dec).
        let coin = |flow: u64| dither(dk, step, flow);
        let n_of = |k: usize, dm: i64| if p.pool[k] <= 0 { 0 } else { kin::round(dm as i128 * p.n[k] as i128, p.pool[k] as i128, coin(20 + k as u64)) as i64 };
        // N limitation: microbes can't build more biomass than the N in what
        // they decay plus the mineral N here allows; the carbon they can't
        // use is respired (overflow; CUE falls as substrate C:N rises,
        // Manzoni & Porporato 2009). No N is ever made.
        let avail = p.nh4 + p.no3;
        // What they keep of the litter's carbon goes by its nitrogen, from the
        // pools' own make-up and paces (not from this step's few µg).
        let kept = if matches!(p.kind, Kind::Flesh | Kind::Food) { [prm.cue[0], prm.cue[1]] } else {
            let (m, s, q) = (p.pool[LIT_M].max(1) as i128, p.pool[LIT_S].max(1) as i128, soft as i128);
            // Eaten a unit of time, in proportion: of the soft pool, of the tough.
            let (em, es) = ((m - q) * (k_m.0 >> 16) + q * (rt.flesh.0 >> 16), p.pool[LIT_S] as i128 * (k_s.0 >> 16));
            // (Its carbon is all its dry matter's, char and all.)
            let all = em + es + ((m - q) * (k_m.0 >> 16) + es) * tissue_char(p.kind) as i128 / 100_000;
            let k = kin::kept_of(all * C_PERMILLE as i128 / 1_000, em * p.n[LIT_M] as i128 / m + es * p.n[LIT_S] as i128 / s);
            [k, k]
        };
        let cn_litter = if matches!(p.kind, Kind::Flesh | Kind::Food) { prm.cn_mic } else { ON_LITTER_CN };
        let char = if matches!(p.kind, Kind::Flesh | Kind::Food) { None } else { Some((tissue_char(p.kind), (p.rots_char - char_of(p, prm.cn_mic)).max(0))) };
        let mut fluxes = Fluxes::new(&d, d_soft, char, death, burnt(death), &prm, kept, cn_litter, avail, n_of, coin);
        // O₂ limitation on the fast clock: never respire more than the cell's O₂ feeds.
        let aerobic = |r: i64| mul(r, aer_share);
        p.eager = false;
        if clock == Clock::Local {
            // The O₂ here now, as if topped up each step over the time owed
            // (it seeps in from the air between steps): a quiet patch's
            // catch-up isn't starved for lack of what would have reached it.
            let can = (book::respirable(c.gas[Gas::Oxygen as usize].0, book::balance(&w.subs[c.substance as usize])) as i128 * dt as i128 / per.max(1) as i128) as i64;
            if aerobic(fluxes.respired) > can {
                p.eager = true;
                let r = aerobic(fluxes.respired).max(1);
                for k in [LIT_M, LIT_S, SOM] { d[k] = (d[k] as i128 * can as i128 / r as i128) as i64 }
                if plants { death = (death as i128 * can as i128 / r as i128) as i64 }
                d_soft = (d_soft as i128 * can as i128 / r as i128) as i64;
                fluxes = Fluxes::new(&d, d_soft, char, death, burnt(death), &prm, kept, cn_litter, avail, n_of, coin);
                if aerobic(fluxes.respired) > can || fluxes.surplus < -avail { return true }
            }
        }
        if fluxes.respired < 0 { tally.refused += 1; return true }

        let aer = aerobic(fluxes.respired);
        let ch = Change { respired: aer, fermented: fluxes.respired - aer, mineralised: fluxes.surplus, coin: dither(dk, step, 40) };
        if (ch.respired, ch.fermented, ch.mineralised) != (0, 0, 0) && book::edit(w, books, at, ch, clock).is_none() { tally.refused += 1; return true }

        // Labels follow the matter.
        for k in [LIT_M, LIT_S, SOM] { p.pool[k] -= d[k]; p.n[k] -= fluxes.n[k] }
        p.pool[MIC] += fluxes.growth - death;
        p.n[MIC] += fluxes.n_growth - fluxes.n_death;
        if plants && fluxes.growth > 0 {
            let (dry, humus) = fluxes.humus;
            // Its nitrogen goes with it (never more of it than its mass).
            let with = (kin::round(fluxes.n_growth as i128 * dry as i128, fluxes.growth as i128, dither(dk, step, 45)) as i64).max(fluxes.n_growth - (fluxes.growth - dry)).min(humus).min(p.n[MIC]);
            p.pool[MIC] -= dry; p.pool[SOM] += humus;
            p.n[MIC] -= with; p.n[SOM] += with;
        }
        // Dead microbes: what wasn't breathed out is humus; in flesh and food
        // it rots with the rest.
        if plants {
            p.pool[SOM] += fluxes.humus_dead;
            p.n[SOM] += fluxes.n_death - fluxes.n_burnt;
        } else {
            p.pool[LIT_M] += death;
            p.n[LIT_M] += fluxes.n_death;
        }
        let nh4_start = p.nh4;
        // The larvae's excreted ammonium is this step's gain too.
        if p.kind == Kind::Flesh && prm.insects { larvae(prm, tally, w, books, at, p, t, dt, per, clock, dither(dk, step, 37)) }
        if p.kind == Kind::Flesh && prm.insects { beetles(prm, tally, w, books, at, p, dt, per, clock, dither(dk, step, 38)) }
        if fluxes.surplus >= 0 {
            p.nh4 += fluxes.surplus;
        } else {
            let need = -fluxes.surplus;
            let from_nh4 = need.min(p.nh4);
            p.nh4 -= from_nh4;
            p.no3 -= need - from_nh4;
        }
        tally.respired[p.kind as usize] += fluxes.respired;
        p.n_short = fluxes.short;
        tally.fermented[p.kind as usize] += fluxes.respired - aer;

        // Ground with urine in it: its own, faster chemistry, in shorter steps.
        if p.kind == Kind::Soil && p.urea + p.alkali > 0 {
            urine(rt, tally, w, books, at, p, nh4_start, t, mul(ft, fw), fw, over < kin::URINE_DEEP, dt, clock, dk, step);
        } else {
        // pH: soil rises with the ammonium a carcass sends into it, from
        // 6.5 by 2 units per 1 500 mg N/kg (Keenan et al. 2019: 6.8 → 8.6–8.8 at
        // ~2 500 mg/kg under beavers), at most 9; a carcass's tissue goes
        // alkaline once it is rotting (ammonification), 6.8 → 8.6.
        let ph = match p.kind {
            Kind::Soil => {
                let mg_per_kg = (p.nh4 as i128 * 1_000_000 / c.solid_mass().0.max(1) as i128) as i64;
                (650 + 220 * mg_per_kg / 2_500).min(900)
            }
            Kind::Flesh => if p.load >= spoil::FLESH.spoiled { 860 } else { 680 },
            _ => 650,
        };
        // Nitrification: a label move within the mineral part, held back in
        // strongly alkaline, ammonia-rich ground (free NH₃ stops the
        // nitrifiers; nitrate under a carcass peaks only once the pH has
        // fallen, Keenan et al. 2019): full below pH 7.8, none above 8.8.
        let inhibit = ((880 - ph).clamp(0, 100) * ONE / 100).min(ONE);
        // Ammonium's losses act on what the step held on average, the mean
        // of before and after this step's mineralisation, not on the whole
        // step's gain as if it had all been there from the start: on a
        // carcass the pool grows 30–100 % a day, and losing from the
        // step-end pool overstated nitrification, ammonia and leaching by
        // ~20 % on day steps against minute steps (operator splitting:
        // gain, then a whole step of loss).
        let exposed = (nh4_start + p.nh4) / 2;
        let nit = decay_at(exposed, rt.nitrify, mul(mul(ft, fw), inhibit), dither(dk, step, 4));
        let nit = nit.min(p.nh4);
        p.nh4 -= nit;
        p.no3 += nit;
        let exposed = (exposed - nit).max(0);

        // Ammonia: from a carcass and the soil, by the free-NH₃ share at
        // this pH and temperature, moist (`fw`: dry ground strands it).
        // The exact first-order share, 1 − e^(−k·f·dt), so neither a minute
        // step nor a day step skews it.
        let k_v = match p.kind { Kind::Flesh => Some(rt.nh3_flesh), Kind::Soil => Some(rt.nh3_soil), _ => None };
        if let (Some(k_v), true) = (k_v, p.nh4 > 0) {
            {
                let dn = kin::take(exposed, k_v, mul(kin::f_nh3(t, ph), fw), dither(dk, step, 35)).min(p.nh4);
                if dn > 0 && book::volatilise(w, books, at, dn, clock) {
                    p.nh4 -= dn;
                    tally.volatilised += dn;
                }
            }
        }

        }

        // Litter that has become humus turns into soil where it lies.
        // (Never while it holds live tissue: a meadow cell stays grass.)
        if p.kind == Kind::Litter && p.pool[LIVE] == 0 && p.live_target == 0 {
            let org = p.organic();
            let org = org - p.pool[LIVE];
            if org > 0 && p.pool[LIT_S] * 1_000 < org * prm.humified_below {
                if book::convert(w, books, at, SOIL, clock) {
                    p.kind = Kind::Soil;
                    p.pool[SOM] += p.pool[LIT_S];
                    p.n[SOM] += p.n[LIT_S];
                    p.pool[LIT_S] = 0;
                    p.n[LIT_S] = 0;
                    tally.humified += 1;
                }
            }
        }
        // The char that rots goes with what it belonged to, as carbon; all but a
        // little, so that humus made a few µg a step isn't short of it.
        let over = p.rots_char - char_of(p, prm.cn_mic) - if p.organic() > 0 { CHAR_IN_HAND } else { 0 };
        if over > 0 {
            let went = book::breathe_char(w, books, at, over, dither(dk, step, 49), clock);
            p.rots_char -= went;
            tally.respired[p.kind as usize] += went;
        }
        look(w, books, at, p, clock);
        p.n_mid = (n_start + p.nh4 + p.no3) / 2;
        true
    }

}

/// The longest urine's chemistry goes in one step: while there is urea to break down, and
/// after. Its pH, which all the rest hangs on, changes by the hour, then by the day.
const UREA_STEP: i64 = DAY_MS / 48;
const ALKALI_STEP: i64 = DAY_MS / 8;

/// Urine's nitrogen in a cell of soil over `dt` ms: urea to ammonium and carbon dioxide
/// ([`kin::UREA_BREAKS`]), ammonium to nitrate, and ammonia to the air, fast if the cell is in
/// the ground's `top` 10 cm. `nh4_start`: the ammonium there before this step's own.
///
/// Urea leaves an equivalent of alkali for each atom of its nitrogen (CO(NH₂)₂ + 3 H₂O →
/// 2 NH₄⁺ + 2 OH⁻ + CO₂), and the soil turns alkaline by that ([`kin::ALKALI_A_PH`]). Each
/// ammonium that turns to nitrate takes two equivalents of it back, and each that leaves
/// as ammonia, or that roots or microbes take up, one, so there is never more alkali than
/// ammonium. Only as much ammonium as there is alkali leaves at urine's pace; the rest goes
/// as any soil's does, so a trace of urine changes next to nothing. So the pH rises within the day and is down again within the week or
/// two, as it is seen to do. (All the cell's nitrate is counted so while any alkali is
/// left; without urine soil makes 1 % as much.)
#[allow(clippy::too_many_arguments)]
fn urine(rt: &Rates, tally: &mut Tally, w: &mut World, books: &mut Books, at: [usize; 3], p: &mut Work, nh4_start: i64, t: Temperature, ft_fw: i64, fw: i64, top: bool, dt: i64, clock: Clock, dk: u64, step: u64) {
    let (was, fresh) = (*p, p.nh4 - nh4_start);
    let litres = |v: i64| v * CELL_VOLUME_ML / 1_000;
    p.alkali = p.alkali.min(p.nh4);
    let n = (dt + if p.urea > 0 { UREA_STEP } else { ALKALI_STEP } - 1).div_euclid(if p.urea > 0 { UREA_STEP } else { ALKALI_STEP }).clamp(1, 48);
    let (breaks, goes, slowly, nitrify) = (Rate(Rate::of(kin::UREA_BREAKS, dt).0 / n as i128), Rate(Rate::of(kin::URINE_AMMONIA, dt).0 / n as i128), Rate(rt.nh3_soil.0 / n as i128), Rate(rt.nitrify.0 / n as i128));
    // What this step's rot made or took comes evenly over it.
    p.nh4 = nh4_start.min(p.nh4);
    let mut lost = 0;
    let coin = |k: i64, flow: u64| dither(dk, step, 100 + 4 * k as u64 + flow);
    let wetted = (book::urea_wetted(w.get(at[0], at[1], at[2])) as i128 * 1_000 / UREA_OF_N) as i64;
    for k in 0..n {
        if fresh > 0 { p.nh4 += fresh * (k + 1) / n - fresh * k / n }
        p.alkali = p.alkali.min(p.nh4);
        let dn = kin::take(p.urea, breaks, mul(kin::f_temp_urea(t), ONE), coin(k, 0)).min(wetted - (was.urea - p.urea)).max(0);
        // Half of it before the rest, half after.
        let half = dn / 2;
        p.urea -= dn;
        p.nh4 += half;
        p.alkali += half;
        let ph = (650 + p.alkali * 100 / litres(kin::ALKALI_A_PH).max(1)).max(650 + 220 * ((p.nh4 as i128 * 1_000_000 / w.get(at[0], at[1], at[2]).solid_mass().0.max(1) as i128) as i64) / 2_500).min(900);
        let inhibit = ((880 - ph).clamp(0, 100) * ONE / 100).min(ONE);
        let nit = kin::take(p.nh4, nitrify, mul(ft_fw, inhibit), coin(k, 1));
        p.nh4 -= nit;
        p.no3 += nit;
        let (loose, how) = (if top { p.alkali.min(p.nh4) } else { 0 }, mul(kin::f_nh3(t, ph), fw));
        let air = kin::take(loose, goes, how, coin(k, 2)) + kin::take(p.nh4 - loose, slowly, how, coin(k, 3));
        p.nh4 -= air;
        lost += air;
        p.alkali = (p.alkali - 2 * nit - air).max(0) + dn - half;
        p.nh4 += dn - half;
    }
    // Then the matter, once for all of it. What can't be booked hasn't happened.
    let broke = was.urea - p.urea;
    let urea = kin::round(broke as i128 * UREA_OF_N, 1_000, dither(dk, step, 98)) as i64;
    if broke > 0 && !book::break_urea(w, books, at, urea, clock) { *p = was; return }
    if lost > 0 { if book::volatilise(w, books, at, lost, clock) { tally.volatilised += lost } else { p.nh4 += lost } }
}

impl Rot {
    /// Checks every patch's labels against its cell: the pools partition
    /// the cell's organic matter exactly, mineral N fits in its mineral part,
    /// and nothing is negative. Returns the first mismatch. On the fast
    /// clock a quiet patch catches up with edits made to its cell by others
    /// only at its own next turn (up to `lazy_max` steps on), so check after
    /// a slow-clock step, or when nothing else has edited the cells.
    pub fn check(&self, sim: &Sim) -> Result<(), String> {
        for (at, p) in &self.patches {
            let p = p.work();
            let c = sim.world.get(at[0], at[1], at[2]);
            if p.organic() != c.solid[VOLATILE].0 {
                return Err(format!("{at:?}: pools {} ≠ volatile {}", p.organic(), c.solid[VOLATILE].0));
            }
            if p.rots_char > c.solid[CHAR].0 || p.rots_char < 0 { return Err(format!("{at:?}: {} µg of char to rot, of {}", p.rots_char, c.solid[CHAR].0)) }
            if p.alkali > p.nh4 { return Err(format!("{at:?}: more alkali than ammonium")) }
            if p.mineral_n() > c.solid[MINERAL].0 { return Err(format!("{at:?}: mineral N over the mineral part")) }
            if p.pool.iter().chain(p.n.iter()).any(|&v| v < 0) || p.nh4 < 0 || p.no3 < 0 {
                return Err(format!("{at:?}: a negative label {p:?}"));
            }
            for k in 0..POOLS { if p.n[k] > p.pool[k] { return Err(format!("{at:?}: pool {k} holds more N than mass")) } }
        }
        Ok(())
    }

    // ---- Interfaces for other workers (design note §5) ----

    /// Tells rot how much of a cell is live plant tissue (roots, reserves,
    /// seeds, live grass: WO25's figures), so it is never decayed.
    /// `live_ug` is dry tissue mass as the plants report it (volatile, char
    /// and mineral parts), taken to be in grass's make-up (grass, grass
    /// roots). Tissue of another make-up (tree roots, reserves and seeds are
    /// wood's) goes through [`Rot::set_live_as`]; a cell mixing both is
    /// exact through [`Rot::set_live_volatile`] with the volatile part
    /// summed. Rot's live pool holds the volatile part, what it would rot. Call it whenever the figure changes. New organic matter in
    /// the cell fills the live pool first, up to this figure; when the
    /// figure falls, live tissue whose matter has left the cell (reserves
    /// moved up) leaves the pool, and the rest has died and becomes root
    /// litter at the next rot step. A rise is labelled live at once, out of
    /// the cell's dead matter (never more than is there). Report a fall
    /// before the next rot step (straight after the plants move matter):
    /// a loss rot has already stepped over was taken from the dead pools,
    /// so a fall reported after it reads as roots dying.
    pub fn set_live(&mut self, at: [usize; 3], live_ug: i64, sim: &Sim) {
        let grass = sim.world.subs[GRASS as usize].composition;
        self.set_live_as(at, live_ug, grass, sim)
    }

    /// [`Rot::set_live`] with the figure already the tissue's volatile part
    /// (rot's own unit): exact for a cell holding tissue of mixed make-up.
    pub fn set_live_volatile(&mut self, at: [usize; 3], volatile_ug: i64, sim: &Sim) {
        self.set_live_as(at, volatile_ug, [1_000, 0, 0], sim)
    }

    /// [`Rot::set_live`] for live tissue of the given composition (parts per
    /// thousand [volatile, char, mineral], as `Substance::composition`).
    pub fn set_live_as(&mut self, at: [usize; 3], tissue_ug: i64, composition: [i64; 3], sim: &Sim) {
        let live = (tissue_ug.max(0) as i128 * composition[0].clamp(0, 1_000) as i128 / 1_000) as i64;
        self.keep(at, live, None, sim)
    }

    /// Tells rot about a grass cell: `live_ug` of live grass and `lying_ug` of
    /// dead grass lying on the ground, dry tissue mass as the plants report
    /// it (grass's make-up). Whatever else is there stands dead: straw, held
    /// off the ground and air-dry, which rot leaves alone as it does the
    /// living, counting only its own water with it. Dew and the damp of the
    /// soil on what lies are the caller's to put in the cell.
    ///
    /// Takes the place of [`Rot::set_live`] for that cell, and like it wants
    /// calling straight after the plants move matter. Both figures come in
    /// one call so that grass that has just died goes straight to the
    /// standing, and only what falls joins the litter. After rot has had
    /// its share, [`Rot::lying`] says what is left.
    pub fn set_grass(&mut self, at: [usize; 3], live_ug: i64, lying_ug: i64, sim: &Sim) {
        let v = sim.world.subs[GRASS as usize].composition[0].clamp(0, 1_000) as i128;
        let of = |dry: i64| (dry.max(0) as i128 * v / 1_000) as i64;
        self.keep(at, of(live_ug), Some(of(lying_ug)), sim)
    }

    /// Dead grass lying in a cell (µg of dry tissue, as [`Rot::set_grass`]
    /// takes it): what it was last told, less what has rotted since.
    pub fn lying(&self, at: [usize; 3], sim: &Sim) -> i64 {
        let v = sim.world.subs[GRASS as usize].composition[0].max(1) as i128;
        self.patches.get(&at).filter(|p| p.kind == Kind::Litter).map_or(0, |p| { let p = p.work(); ((p.organic() - p.pool[LIVE]) as i128 * 1_000 / v) as i64 })
    }

    /// Labels `live_ug` (volatile part) of a cell live, and with `lying` all
    /// the rest but that much as standing dead.
    fn keep(&mut self, at: [usize; 3], live_ug: i64, lying: Option<i64>, sim: &Sim) {
        // A cell not yet tracked is adopted here. Either way the live tissue
        // already in it is labelled live at once, so roots that grew before
        // this call (or before rot came along) don't rot.
        let fresh = !self.patches.contains_key(&at);
        // Only soil and grass are adopted here (with the live share named, a
        // meadow's dead grass rots and its live grass doesn't); a live
        // tree's wood must not start to rot, and nothing live needs no patch.
        if fresh {
            let c = sim.world.get(at[0], at[1], at[2]);
            if (live_ug <= 0 && lying.is_none()) || !(c.substance == SOIL || c.substance == GRASS) || !self.adopt(sim, at) { return }
        }
        let vol = sim.world.get(at[0], at[1], at[2]).solid[VOLATILE].0;
        let live_ug = live_ug.min(vol);
        let Some(stored) = self.patches.get_mut(&at) else { return };
        let mut p = stored.work();
        // (A cell of soil has none standing. Told nothing, what stood stands.)
        p.standing = match lying { Some(l) if p.kind == Kind::Litter => (vol - live_ug - l).max(0), Some(_) => 0, None => p.standing.min(vol - live_ug) };
        p.live_target = live_ug.max(0) + p.standing;
        p.reported = true;
        // Matter added since the last step is filed first (filling the live
        // pool up to the new figure), as the step would.
        if !fresh { let c = *sim.world.get(at[0], at[1], at[2]); reconcile(&mut p, &c, &self.params) }
        let named = char_of(&p, self.params.cn_mic);
        // Live tissue the plants report beyond what is labelled live is
        // already in the cell (the plants grow, then report): relabel it.
        // In a cell rot already tracks, it was filed as fresh litter at the
        // last step, so it comes from litter first; in a cell just adopted,
        // from what adoption filed as humus.
        // Litter (grass standing live and dead) holds its live tissue as
        // the same mix of metabolic and structural matter as its dead: take
        // it from both in proportion first, so what's left still reads as
        // fresh litter (not as structural-free humus, which would turn the
        // cell to soil).
        if p.kind == Kind::Litter {
            let want = (p.live_target - p.pool[LIVE]).max(0);
            // (A cell just taken on was given microbes for all that is in it:
            // what isn't rotting has no share in them.)
            let mic = if fresh { p.pool[MIC] } else { 0 };
            let lit = p.pool[LIT_M] + p.pool[LIT_S] + mic;
            if want > 0 && lit > 0 {
                let take = want.min(lit);
                let of = |pool: i64| (take as i128 * pool as i128 / lit as i128) as i64;
                let (m_m, m_mic) = (of(p.pool[LIT_M]), of(mic));
                for (k, m) in [(MIC, m_mic), (LIT_M, m_m), (LIT_S, take - m_m - m_mic)] {
                    let m = m.min(p.pool[k]);
                    if m == 0 { continue }
                    let n = if p.pool[k] > 0 { (p.n[k] as i128 * m as i128 / p.pool[k] as i128) as i64 } else { 0 };
                    p.pool[k] -= m;
                    p.n[k] -= n;
                    p.pool[LIVE] += m;
                }
            }
        }
        // Never out of protein (lost blood) while there is anything else: living
        // tissue is far too poor in nitrogen to have been filed as that.
        let soft = if p.kind == Kind::Soil { protein(p.pool[LIT_M], p.n[LIT_M], self.params.cn_mic) } else { 0 };
        let order = if fresh { [SOM, LIT_S, LIT_M, MIC, LIT_M] } else { [LIT_M, LIT_S, SOM, MIC, LIT_M] };
        for (turn, k) in order.into_iter().enumerate() {
            let want = (p.live_target - p.pool[LIVE]).max(0);
            let spared = if k == LIT_M && turn < 4 { soft } else { 0 };
            let (there, its_n) = (p.pool[k] - spared, (p.n[k] - n_of_dry(spared, SOFT_CN)).max(0));
            let m = want.min(there);
            if m <= 0 { continue }
            let n = (its_n as i128 * m as i128 / there as i128) as i64;
            p.pool[k] -= m;
            p.n[k] -= n;
            p.pool[LIVE] += m;
        }
        // Named for what it is, its char is too: no more of it to rot, or less.
        let c = sim.world.get(at[0], at[1], at[2]);
        p.rots_char = (p.rots_char + char_of(&p, self.params.cn_mic) - named).clamp(0, c.solid[CHAR].0.max(0));
        *stored = Patch::store(&p);
    }

    /// Live plant tissue rot holds labelled live in a cell (µg): what the
    /// plant layer last reported, less what has since left the cell. With
    /// rot on, the soil's own humus decays slowly, so "organic matter above
    /// the soil's base share" undercounts roots; this is the figure to read.
    pub fn live(&self, at: [usize; 3]) -> i64 { self.patches.get(&at).map_or(0, |p| { let p = p.work(); p.pool[LIVE] - p.standing }) }

    /// Plant-available mineral N in a soil cell (µg N).
    pub fn soil_n(&self, at: [usize; 3]) -> i64 { self.patches.get(&at).map_or(0, |p| p.nh4 as i64 + p.no3 as i64) }

    /// Mineral N in a soil cell as (ammonium, nitrate), µg, for the plants
    /// (WO25: scorched by the one, fed by the other); None where rot tracks
    /// no soil, which is ordinary ground, in balance ([`Rot::soil_n`] says 0
    /// there).
    pub fn soil_nitrogen(&self, at: [usize; 3]) -> Option<(i64, i64)> {
        self.patches.get(&at).filter(|p| p.kind == Kind::Soil).map(|p| (p.nh4 as i64, p.no3 as i64))
    }

    /// Nitrogen (µg) that rot would turn mineral in `ms` in a cell of soil it
    /// does not track, from the humus there, `over` cells of soil below the
    /// surface, at temperature `t`, under living plants or not (`covered`, as
    /// [`Rot::set_covered`] would say): for ground in balance, which nobody has disturbed (WO25's pool for each column).
    /// Changes nothing. A soil's microbes eat as much humus as they always
    /// have there, so what they build, die back to and leave as humus again
    /// is taken as settled; [`Rot::adopt`]ed ground comes to the same after a
    /// few years. It is humus's alone: fresh dead grass on or in the soil
    /// ties nitrogen up as it rots (more than its own), and whoever keeps the
    /// count has to take that off.
    pub fn quiet_release(&self, c: &Cell, over: usize, t: Temperature, covered: bool, subs: &[Substance], ms: i64) -> i64 {
        if c.substance != SOIL || ms <= 0 { return 0 }
        let p = &self.params;
        let env = mul(mul(mul(kin::f_temp_humus(t), kin::f_wet_humus(wfps(c, subs))), if p.by_depth { depth_share(over) } else { ONE }), if covered { kin::UNDER_PLANTS } else { ONE });
        let eaten = kin::take(c.solid[VOLATILE].0.max(0), Rate::of(p.k_som, ms), env, 1 << 31);
        // (In dry matter from here: the char that rots with it is as much humus.)
        let eaten = with_char(eaten, HUMUS_CHAR) as i128;
        // Of a gram of humus eaten, `cue` is kept, some as humus at once, the
        // rest as microbes; those die as fast, and some of them is humus again.
        let kept = eaten * p.cue[2] as i128 / 1_000;
        let (back, gone) = (p.death_to_som as i128, (p.death_to_som + p.death_breathed).max(1) as i128);
        let humus = kept * HUMUS_OF_KEPT as i128 / 1_000;
        let humus = humus + (kept - humus) * back / gone;
        let (out, returned) = (n_of_dry(eaten as i64, p.cn_som), n_of_dry(humus as i64, p.cn_mic));
        (out - returned).max(0)
    }

    /// Hands a soil cell rot has taken on the nitrogen its roots could have
    /// had there (µg; WO25's pool for the column), in place of the usual guess
    /// of a new cell's ammonium and nitrate, 0 included. What came in since
    /// (urine, a carcass's) stays. It was in the humus till now, so it comes
    /// out of the humus's. Once for each cell in [`Rot::on_a_guess`]; exact
    /// before rot's next step, and nearly so after, as some of the guess may
    /// have been leached or taken up by then. Returns what there was room for.
    pub fn give_n(&mut self, at: [usize; 3], n_ug: i64, sim: &Sim) -> i64 {
        let Some(stored) = self.patches.get_mut(&at).filter(|p| p.kind == Kind::Soil) else { return 0 };
        let mut p = stored.work();
        if let Some((a, b)) = p.guess.take() {
            // Each out of its own, then what has turned into the other.
            let (from_a, from_b) = (a.min(p.nh4), b.min(p.no3));
            p.nh4 -= from_a;
            p.no3 -= from_b;
            let turned = (a - from_a).min(p.no3);
            p.no3 -= turned;
            p.nh4 -= (b - from_b).min(p.nh4);
        }
        let room = (sim.world.get(at[0], at[1], at[2]).solid[MINERAL].0 - p.mineral_n()).max(0);
        let n = n_ug.max(0).min(p.n[SOM]).min(room);
        p.nh4 += n;
        p.n[SOM] -= n;
        *stored = Patch::store(&p);
        n
    }

    /// The soil cells whose nitrogen is still the guess they were taken on
    /// with: those whoever keeps count of quiet ground (WO25) has yet to hand
    /// over ([`Rot::give_n`]), however they came to be tracked. Looks through
    /// every patch: for once a day, not once a tick.
    pub fn on_a_guess(&self) -> impl Iterator<Item = [usize; 3]> + '_ {
        self.patches.iter().filter(|(_, p)| p.flags & GUESSED != 0).map(|(&at, _)| at)
    }

    /// Adds nitrogen (µg) to a soil cell's ammonium. It takes the cell on if rot
    /// doesn't track it yet. It is counted within the mineral matter the
    /// cell holds by then, which is the caller's to put
    /// there and book, before this. From there it is nitrified,
    /// leached, taken up or lost as ammonia as any other. Urine comes through
    /// [`Rot::add_urea`], which also turns the soil alkaline. Returns how much
    /// went in: 0 anywhere but soil.
    pub fn add_ammonium(&mut self, sim: &Sim, at: [usize; 3], n_ug: i64) -> i64 {
        let c = *sim.world.get(at[0], at[1], at[2]);
        if n_ug <= 0 || c.substance != SOIL || !self.patches.contains_key(&at) && !self.adopt(sim, at) { return 0 }
        let Some(stored) = self.patches.get_mut(&at).filter(|p| p.kind == Kind::Soil) else { return 0 };
        let mut p = stored.work();
        let n = n_ug.min((c.solid[MINERAL].0 - p.mineral_n()).max(0));
        p.nh4 += n;
        *stored = Patch::store(&p);
        n
    }

    /// Hands over urine's urea (`urea` µg, which the caller has put in the cell as mineral
    /// matter, with its water: `fv_body::urine`). From rot's next step on it breaks down
    /// to ammonium and carbon dioxide ([`book::break_urea`]), half in some hours
    /// ([`kin::UREA_BREAKS`]). Returns the nitrogen in it, or None if it can't
    /// be taken now: the cell isn't soil, or it holds too
    /// little water or mineral matter. Then
    /// the caller still has the urea to hand over later.
    pub fn add_urea(&mut self, sim: &mut Sim, at: [usize; 3], urea: i64) -> Option<i64> {
        let w = &sim.world;
        if at[0] >= w.nx || at[1] >= w.ny || at[2] >= w.nz || w.get(at[0], at[1], at[2]).substance != SOIL { return None }
        let c = *w.get(at[0], at[1], at[2]);
        if urea <= 0 || urea > book::urea_wetted(&c) { return None }
        if !self.patches.contains_key(&at) && !self.adopt(sim, at) { return None }
        let stored = self.patches.get_mut(&at).filter(|p| p.kind == Kind::Soil)?;
        let mut p = stored.work();
        if urea > c.solid[MINERAL].0 - p.mineral_n() { return None }
        let n = (urea as i128 * 1_000 / UREA_OF_N) as i64;
        p.urea += n;
        *stored = Patch::store(&p);
        Some(n)
    }

    /// The nitrogen (µg) of urine's urea that hasn't broken down yet in a cell of soil:
    /// not ammonium ([`Rot::soil_nitrogen`]) until it does.
    pub fn whole_urea(&self, at: [usize; 3]) -> i64 { self.patches.get(&at).map_or(0, |p| p.urea as i64) }

    /// Takes up to `want` µg of mineral N out of the patch's labels (ammonium
    /// first). Returns what it took. Labels only: what they were part of stays
    /// in the cell's `solid[MINERAL]` as other mineral, and a plant takes the
    /// minerals of its new tissue from the soil itself (WO25).
    pub fn soil_take_n(&mut self, at: [usize; 3], want: i64) -> i64 {
        let Some(stored) = self.patches.get_mut(&at) else { return 0 };
        let mut p = stored.work();
        let a = want.max(0).min(p.nh4);
        p.nh4 -= a;
        let b = (want.max(0) - a).min(p.no3);
        p.no3 -= b;
        *stored = Patch::store(&p);
        a + b
    }

    /// How busy the decomposers in a cell are, 0–255 (for mould and drawing).
    pub fn decomposer_activity(&self, at: [usize; 3]) -> u8 {
        let Some(p) = self.patches.get(&at) else { return 0 };
        let p = p.work();
        let org = (p.organic() - p.pool[LIVE]).max(1);
        (p.pool[MIC] as i128 * 255 * 1_000 / (org as i128 * 20)).min(255) as u8
    }

    /// What a carcass or food store looks and smells like now (WO26: what a
    /// scavenger sees; WO21: a spoiled store).
    pub fn rot_state(&self, at: [usize; 3]) -> Option<RotState> {
        let p = self.patches.get(&at)?.work();
        let remaining = p.organic() - p.pool[LIVE];
        let left_pm = if p.start > 0 { (remaining as i128 * 1_000 / p.start as i128) as i64 } else { 0 };
        let stage = if p.kind == Kind::Flesh || p.kind == Kind::Food {
            spoil::stage(spoil::guild(p.kind), p.load, left_pm)
        } else { Stage::Active };
        let g = spoil::guild(p.kind);
        let load = if p.load <= 0 { 0 } else { ((p.load - g.start).max(0) as i64 * 255 / (g.max - g.start).max(1) as i64).min(255) as u8 };
        let fur = if p.kind == Kind::Flesh { spoil::fur(left_pm) } else { 0 };
        Some(RotState { stage, remaining_ug: remaining, left_permille: left_pm, decomposer_load: load, spoiled: p.load >= g.spoiled, fur })
    }

    /// A carcass or food the caller has placed (and booked) at `at` starts
    /// rotting here (WO26 `rot_deposit`: the matter is the caller's to put
    /// in the cell as `flesh` or `food`; this only starts the labels).
    pub fn rot_deposit(&mut self, sim: &Sim, at: [usize; 3]) -> bool { self.adopt(sim, at) }

    /// Tells rot that `volatile_ug` of what a cell now holds is soft animal
    /// matter just put in it (lost blood soaking into soil: WO24), so it
    /// rots as that and not as grass litter: in the quick pool, with
    /// protein's nitrogen. The matter is the caller's to put in the cell and
    /// book; call this straight after, before rot's next step. False, and
    /// nothing done, where nothing rots (stone, brick, air).
    pub fn add_soft(&mut self, sim: &Sim, at: [usize; 3], volatile_ug: i64) -> bool {
        let c = *sim.world.get(at[0], at[1], at[2]);
        // A cell new to rot is taken on as it was before this came.
        let mut before = c;
        before.solid[VOLATILE].0 = (c.solid[VOLATILE].0 - volatile_ug.max(0)).max(1);
        if !self.patches.contains_key(&at) && !self.adopt_as(sim, at, before) { return false }
        let Some(stored) = self.patches.get_mut(&at) else { return false };
        let mut p = stored.work();
        // Only as much as really is new.
        let new = volatile_ug.clamp(0, (c.solid[VOLATILE].0 - p.organic()).max(0));
        p.pool[LIT_M] += new;
        p.n[LIT_M] += n_of_dry(new, SOFT_CN);
        reconcile(&mut p, &c, &self.params);
        *stored = Patch::store(&p);
        true
    }

    /// Takes up to `want` µg of a carcass's or store's organic matter for an
    /// eater (scavenger, villager): moves it out of the cell into the
    /// caller's hands, keeping its temperature, and returns the dry mass
    /// taken. The caller books it into the eater in the same step, so the
    /// books stay exact (the matter leaves the world here only through the
    /// returned amount; see `take_matter`).
    pub fn rot_take(&mut self, sim: &mut Sim, at: [usize; 3], want: i64) -> i64 {
        let Some(p) = self.patches.get(&at) else { return 0 };
        let want = want.max(0).min(p.pool[LIT_M] as i64 + p.pool[LIT_S] as i64 + p.pool[MIC] as i64);
        if want == 0 { return 0 }
        // (Of plants, a bite takes its share of the char too: left behind, it
        // would count as charcoal.)
        let dead = p.organic() - p.pool[LIVE] as i64;
        let char = (p.rots_char as i128 * want as i128 / dead.max(1) as i128) as i64;
        let got = sim.edit_kept(|w, books| book::take_matter(w, books, at, want, char));
        if let Some(p) = self.patches.get_mut(&at) { let c = *sim.world.get(at[0], at[1], at[2]); let mut q = p.work(); reconcile(&mut q, &c, &self.params); if got > 0 { q.rots_char = (p.rots_char as i64 - char).clamp(0, c.solid[CHAR].0.max(0)) } *p = Patch::store(&q) }
        got
    }

    /// Visible colonies, one per exposed face (a face whose neighbour holds
    /// no solid), for drawing (WO28's fv-draw, WO19's sandbox, WO25's
    /// time-lapse): mould on wood and litter from the VTT index, on food
    /// from its spoilage count. Coordinates are the world's cells.
    pub fn covers(&self, sim: &Sim) -> Vec<fv_draw::Cover> {
        use fv_draw::{Cover, Face, Growth};
        let w = &sim.world;
        let mut out = Vec::new();
        let faces = [(Face::Top, [0i64, 0, 1]), (Face::Bottom, [0, 0, -1]), (Face::PlusX, [1, 0, 0]), (Face::MinusX, [-1, 0, 0]), (Face::PlusY, [0, 1, 0]), (Face::MinusY, [0, -1, 0])];
        let open = |at: &[usize; 3], d: [i64; 3]| {
            let n = [at[0] as i64 + d[0], at[1] as i64 + d[1], at[2] as i64 + d[2]];
            let inside = n[0] >= 0 && n[1] >= 0 && n[2] >= 0 && (n[0] as usize) < w.nx && (n[1] as usize) < w.ny && (n[2] as usize) < w.nz;
            !inside || { let nc = w.get(n[0] as usize, n[1] as usize, n[2] as usize); nc.substance == NONE || nc.solid_mass().0 == 0 }
        };
        for (at, p) in &self.patches {
            let p = p.work();
            // A carcass's coat (WO28's fur cover) on each exposed face: how
            // much is left (`spoil::fur`; hide that dried early keeps its
            // hair), its colour, and how matted it is by the flesh's water.
            if p.kind == Kind::Flesh {
                let c = w.get(at[0], at[1], at[2]);
                let mc = spoil::moisture_beside(c, mixed_fat(c, &p, &w.subs), &w.subs);
                if p.start <= 0 { continue }
                let left = ((p.organic() - p.pool[LIVE]) as i128 * 1_000 / p.start as i128) as i64;
                // Hide that dries (2.3 g/g fresh → 0.3 g/g leathery) keeps its
                // hair as it mummifies: up to half its coat, by how dry.
                let kept = (2_300 - mc).clamp(0, 2_000) / 4;
                let amount = (spoil::fur(left) as i64).max(kept * 255 / 1_000).clamp(0, 255) as u8;
                if amount == 0 || subs::is_bone(&w.subs, c.substance) { continue }
                // A fresh coat is dry, however wet the flesh under it: it's
                // fouled by the body's own fluids once that breaks down,
                // fully by the time a quarter has gone. (Labelled gap: rain
                // on a carcass doesn't wet it.)
                let fouled = ((1_000 - left) * 4).clamp(0, 1_000);
                let wet = ((mc - 300).clamp(0, 2_000) * 255 / 2_000 * fouled / 1_000) as u8;
                let coat = self.coats.get(at).copied().unwrap_or(Growth::COAT);
                for (face, d) in faces {
                    if open(at, d) { out.push(Cover { at: [at[0] as i32, at[1] as i32, at[2] as i32], face, growth: Growth::Fur { coat }, amount, depth: COAT_PILE, wet }) }
                }
                continue;
            }
            let (amount, depth) = match p.kind {
                Kind::Wood | Kind::Litter => (mould::coverage(p.mould), (p.mould * 40 / mould::M_UNIT).min(255) as u8),
                Kind::Food => {
                    // A few colonies per face (2–4, seeded), each a disc of
                    // radius `mould` (0.1 mm), over a face of CELL_MM².
                    let spots = 2 + (dither(key(*at), 0, 10) % 3) as i64;
                    let r = p.mould as i64; // 0.1 mm
                    let face = (CELL_MM * 10) * (CELL_MM * 10);
                    let area = spots * 355 * r * r / 113; // π ≈ 355/113
                    let amount = (area * 255 / face).min(255) as u8;
                    // Depth as maturity: young white fuzz, older green to black (WO28 colours it).
                    (amount, (r / 2).clamp(0, 255) as u8)
                }
                _ => (0, 0),
            };
            if amount == 0 { continue }
            let c = w.get(at[0], at[1], at[2]);
            let wet = (mould::moisture(&dead_view(c, &p, &w.subs)) * 255 / 1_500).clamp(0, 255) as u8;
            for (face, d) in faces {
                if open(at, d) {
                    // Wood and litter: the shaded, wet underside grows most,
                    // the sides half, the sunlit top that dries between rains
                    // little (a labelled rule of thumb until surface wetness
                    // is read per face).
                    let amount = match (p.kind, face) {
                        (Kind::Wood | Kind::Litter, Face::Top) => (amount as u32 * 15 / 100) as u8,
                        (Kind::Wood | Kind::Litter, Face::Bottom) => amount,
                        (Kind::Wood | Kind::Litter, _) => amount / 2,
                        _ => amount,
                    };
                    if amount == 0 { continue }
                    out.push(Cover { at: [at[0] as i32, at[1] as i32, at[2] as i32], face, growth: Growth::Mould, amount, depth, wet });
                }
            }
        }
        out
    }

    /// Totals over every patch, for reports.
    pub fn sums(&self) -> Sums {
        let mut s = Sums::default();
        s.respired = self.respired.iter().map(|&v| v as i128).sum();
        for p in self.patches.values() {
            let p = p.work();
            for k in 0..POOLS { s.pool[k] += p.pool[k] as i128; s.n[k] += p.n[k] as i128 }
            s.nh4 += p.nh4 as i128;
            s.no3 += p.no3 as i128;
            s.urea += p.urea as i128;
        }
        s
    }
}

/// A carcass's stage (Payne 1965; Anderson & VanLaerhoven 1996), or a food
/// store's: Fresh, then Bloat (spoiled, little mass lost), Active, Advanced,
/// Dry.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage { Fresh, Bloat, Active, Advanced, Dry }

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct RotState {
    pub stage: Stage,
    pub remaining_ug: i64,
    /// Organic matter left, per mille of what was there at the start.
    pub left_permille: i64,
    /// Spoilage organisms, 0 (fresh) … 255 (as many as there will be).
    pub decomposer_load: u8,
    /// Past the spoilage threshold (off-odours, slime, visible mould).
    pub spoiled: bool,
    /// A carcass's outside still covered in hide and hair, 0 … 255: whole
    /// while fresh and bloated, slipping off in patches through active
    /// decay, tufts on the remains after. 0 for anything but flesh. (Hide
    /// that dried early keeps its hair: a renderer can read that from the
    /// cell's water.)
    pub fur: u8,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Sums { pub pool: [i128; POOLS], pub n: [i128; POOLS], pub nh4: i128, pub no3: i128, pub urea: i128, pub respired: i128 }

/// What a step's decay does, worked out once so a throttle can redo it.
struct Fluxes {
    /// N leaving each pool with its decayed mass.
    n: [i64; POOLS],
    /// Dry mass the microbes gain, and its N.
    growth: i64,
    n_growth: i64,
    /// N in microbes that died, and in those of them breathed out.
    n_death: i64,
    n_burnt: i64,
    /// N released to (positive) or taken from (negative) the mineral pools.
    surplus: i64,
    /// Organic matter respired (µg).
    respired: i64,
    /// N the microbes would have used at full efficiency but couldn't get.
    short: i64,
    /// Of what they gain, what is humus at once: its dry mass, and its volatile
    /// part; and the volatile part of the dead who are humus. The rest of each
    /// is made up of char that the plants brought ([`HUMUS_CHAR`]), and as much
    /// volatile matter is breathed out in its place.
    humus: (i64, i64),
    humus_dead: i64,
}

impl Fluxes {
    fn new(d: &[i64; POOLS], d_soft: i64, char: Option<(i64, i64)>, death: i64, burnt: i64, prm: &Params, kept: [i64; 2], cn_litter: i64, avail: i64, n_of: impl Fn(usize, i64) -> i64, coin: impl Fn(u64) -> u32) -> Fluxes {
        let mut n = [0i64; POOLS];
        for k in [LIT_M, LIT_S, SOM] { n[k] = n_of(k, d[k]) }
        let n_in = n[LIT_M] + n[LIT_S] + n[SOM];
        let decayed = d[LIT_M] + d[LIT_S] + d[SOM];
        // Growth at the carbon-use efficiencies, capped by the N there is:
        // microbes are built at their own C:N, which goes by their food.
        // (`char`: the plant tissue's, None in flesh and food. With it, what they
        // eat is all the dry matter; lost blood has none.
        // In 1/100 000 µg, so that a step's few µg aren't rounded down.)
        let (tissue, spare) = char.unwrap_or((0, 0));
        let humus_char = if char.is_some() { HUMUS_CHAR } else { 0 };
        let (plant, humus) = ((100_000 + tissue) as i128, (100_000 + humus_char) as i128);
        let on_litter = ((d[LIT_M] - d_soft) as i128 * plant + d_soft as i128 * 100_000) * kept[0] as i128 + d[LIT_S] as i128 * plant * kept[1] as i128;
        let on_humus = d[SOM] as i128 * humus * prm.cue[2] as i128;
        let by_cue = kin::round(on_litter + on_humus, 100_000_000, coin(30)) as i64;
        let (cn_l, cn_h) = (cn_litter.max(1), prm.cn_mic.max(1));
        // Of the two together, in units of 1/`per`.
        let (cn, per) = if cn_l == cn_h || on_litter <= 0 { (cn_h, 1) } else {
            (((on_litter + on_humus) * (cn_l * cn_h * 1_024) as i128 / (on_litter * cn_h as i128 + on_humus * cn_l as i128)) as i64, 1_024)
        };
        let n_cap = n_in + avail.max(0);
        let by_n = (n_cap as i128 * (cn * 1_000) as i128 / (per * C_PERMILLE) as i128) as i64;
        let growth = by_cue.min(by_n).min(decayed).max(0);
        let n_in_them = |dry: i64, flow| kin::round((dry * C_PERMILLE * per) as i128, (1_000 * cn) as i128, coin(flow)) as i64;
        let (short, n_growth) = (n_in_them((by_cue - growth).max(0), 31), n_in_them(growth, 32));
        let n_growth = n_growth.min(n_cap);
        let n_death = n_of(MIC, death);
        // Shared by mass, by the coin.
        let n_burnt = if burnt > 0 { (kin::round(n_death as i128 * burnt as i128, death as i128, coin(34)) as i64).min(burnt) } else { 0 };
        let (mut growth, mut n_growth) = (growth, n_growth);
        let mut surplus = n_in - n_growth;
        let mut respired = decayed - growth - surplus;
        // Rounding up a few µg can make that −1 or −2: grow that much less
        // (microbial N stays within microbial mass), never respire less
        // than nothing.
        if respired < 0 {
            growth = (growth + respired).max(0);
            n_growth = n_growth.min(growth);
            surplus = n_in - n_growth;
            respired = decayed - growth - surplus;
        }
        // Humus is part char, taken from what the plants or older humus brought
        // and no longer need; as much of the microbes' own matter is breathed out
        // in its place. Where there is none (they lived on blood), it does without.
        let dry = if char.is_none() { 0 } else { kin::round((growth * HUMUS_OF_KEPT) as i128, 1_000, coin(44)) as i64 };
        let dead = if char.is_none() { 0 } else { death - burnt };
        let freed = spare + kin::round((d[LIT_M] - d_soft + d[LIT_S]) as i128 * tissue as i128 + d[SOM] as i128 * humus_char as i128, 100_000, coin(48)) as i64;
        let of = |dry: i64, flow| kin::round(dry as i128 * humus_char as i128, humus, coin(flow)) as i64;
        let first = of(dry, 46).min(freed);
        let second = of(dead, 47).min(freed - first);
        let (for_char, humus, humus_dead) = (first + second, (dry, dry - first), dead - second);
        // Matter never holds more nitrogen than it weighs. What the microbes and the
        // humus can't hold, now that char stands in for some of it, is freed with the
        // rest: a microgram here and there, but it once left humus of nothing but it.
        let over = (n_growth - (growth - first)).max(0);
        (n_growth, surplus, respired) = (n_growth - over, surplus + over, respired - over);
        let n_burnt = n_burnt.max(n_death - if char.is_some() { humus_dead } else { death });
        Fluxes { n, growth, n_growth, n_death, n_burnt, surplus: surplus + n_burnt, respired: respired + burnt - n_burnt + for_char, short, humus, humus_dead }
    }
}

/// Brings the labels back in line with the cell when something else
/// changed its organic matter (fire, a plant growing, a scavenger): the
/// difference is shared over the pools in proportion, the last taking the
/// remainder; new matter of the cell's own kind joins the litter.
fn reconcile(p: &mut Work, c: &Cell, prm: &Params) {
    let (org, char) = (p.organic(), char_of(p, prm.cn_mic));
    refile(p, c, prm);
    // New matter brings its own char. What goes takes it along: an eater carries
    // it off, and a fire leaves it behind as charcoal, which never rots.
    let (org1, char1) = (p.organic(), char_of(p, prm.cn_mic));
    if org1 > org { p.rots_char += (char1 - char).max(0) } else if org1 < org { p.rots_char = (p.rots_char as i128 * char1 as i128 / char.max(1) as i128).min(p.rots_char as i128) as i64 }
    // Never more than there is: where char itself burns, charcoal goes first.
    p.rots_char = p.rots_char.clamp(0, c.solid[CHAR].0.max(0));
    // (A fire can take what was kept from rot too.)
    p.standing = p.standing.min(p.pool[LIVE]);
}
fn refile(p: &mut Work, c: &Cell, prm: &Params) {
    clamp_mineral_n(p, c);
    let vol = c.solid[VOLATILE].0;
    let org = p.organic();
    // Live tissue the plant layer no longer counts: if the matter has gone
    // too (reserves moved out), it leaves the LIVE pool first; what's left
    // over has died, and becomes root litter.
    let excess = (p.pool[LIVE] - p.live_target).max(0);
    if excess > 0 {
        let gone = (org - vol).clamp(0, excess);
        p.pool[LIVE] -= gone;
        let dead = excess - gone;
        if dead > 0 {
            p.pool[LIVE] -= dead;
            // Dead live tissue: grass shoots standing in a grass cell, or fine
            // roots in soil: 0.7 % nitrogen, so C:N 69 (the median of grasses'
            // in Freschet et al. 2017, read off a figure by WO25, whose living
            // roots hold the same, so less is made as they die: it is still ours to give
            // them on filing, until WO25 hands over what they held), lignin 20 %.
            let (lig, cn) = if p.kind == Kind::Litter { quality(GRASS) } else { (200, 69) };
            let m = dead * metabolic_share(lig, cn) / 1_000;
            p.pool[LIT_M] += m;
            p.pool[LIT_S] += dead - m;
            p.n[LIT_M] += n_of_dry(with_char(dead, tissue_char(p.kind)), cn).min(m);
        }
    }
    let org = p.organic();
    if vol == org { return }
    if vol > org {
        let mut add = vol - org;
        // New matter is live tissue first, up to what the plant layer says.
        let to_live = add.min((p.live_target - p.pool[LIVE]).max(0));
        p.pool[LIVE] += to_live;
        add -= to_live;
        if add == 0 { return }
        match p.kind {
            // New organic matter in soil is fresh litter: thatch of dead
            // grass falling in (WO25) and dead roots, at grass quality.
            Kind::Soil => {
                let (lig, cn) = quality(GRASS);
                let m = add * metabolic_share(lig, cn) / 1_000;
                p.pool[LIT_M] += m;
                p.pool[LIT_S] += add - m;
                p.n[LIT_M] += n_of_dry(with_char(add, PLANT_CHAR), cn).min(m);
            }
            _ => {
                let (lig, cn) = quality(c.substance);
                let fm = if p.kind == Kind::Wood { 0 } else { metabolic_share(lig, cn) };
                let m = add * fm / 1_000;
                p.pool[LIT_M] += m;
                p.pool[LIT_S] += add - m;
                let n_add = n_of_dry(with_char(add, tissue_char(p.kind)), cn).min(m);
                p.n[LIT_M] += n_add;
            }
        }
        let _ = prm;
        return;
    }
    // Less matter than labelled (a fire, an eater, a plant taking matter
    // back): take it from the dead pools in proportion; live tissue only
    // loses what the plant layer says it lost (above), or, last, whatever
    // the dead pools couldn't give.
    let take = org - vol;
    let dead = org - p.pool[LIVE];
    let mut taken = 0i64;
    for k in 0..LIVE {
        let t = if k == LIVE - 1 { (take - taken).min(p.pool[k]) } else { (take as i128 * p.pool[k] as i128 / dead.max(1) as i128) as i64 };
        let t = t.min(p.pool[k]);
        let nt = if p.pool[k] > 0 { (p.n[k] as i128 * t as i128 / p.pool[k] as i128) as i64 } else { 0 };
        p.pool[k] -= t;
        p.n[k] -= nt;
        taken += t;
    }
    // Any remainder left by a pool that ran dry comes from the largest; out
    // of what is kept from rot, the straw goes first, and the living last.
    let mut short = take - taken;
    while short > 0 {
        let k = (0..POOLS).max_by_key(|&k| p.pool[k]).unwrap();
        let t = short.min(p.pool[k]);
        if t == 0 { break }
        p.pool[k] -= t;
        short -= t;
        if p.n[k] > p.pool[k] { p.n[k] = p.pool[k] }
        if k == LIVE {
            let straw = t.min(p.standing);
            p.standing -= straw;
            p.live_target = (p.live_target - straw).max(0);
        }
    }
}

/// Mineral N can't exceed the cell's mineral part (a plant or a scavenger
/// may take mineral matter without telling us): the excess label goes,
/// nitrate first, then ammonium, then urea.
fn clamp_mineral_n(p: &mut Work, c: &Cell) {
    if urea_of(p.urea) > c.solid[MINERAL].0 { p.urea = (c.solid[MINERAL].0.max(0) as i128 * 1_000 / UREA_OF_N) as i64 }
    let min = c.solid[MINERAL].0 - urea_of(p.urea);
    if p.nh4 + p.no3 > min {
        let over = p.nh4 + p.no3 - min;
        let a = over.min(p.no3);
        p.no3 -= a;
        p.nh4 -= over - a;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Straw kept as a share of a patch's 24 spare bits comes back to the µg.
    #[test]
    fn straw_comes_back_from_its_share_to_the_microgram() {
        for kept in [1i64, 3, 1_000, 3_799_999, 8_388_607] {
            for k in 0..=1_000 {
                let straw = (kept as i128 * k / 1_000) as i64;
                assert_eq!(straw_of(straw_share(straw, kept), kept), straw, "{straw} of {kept}");
            }
        }
    }

    /// However few micrograms a step moves, and however the coins fall: nothing gains
    /// more nitrogen than mass, nothing less than nothing is breathed out, and mass and
    /// nitrogen add up. (Soak seed 7300137: the first microgram of humus in a tuft by a
    /// campfire was all nitrogen.)
    #[test]
    fn a_step_of_a_few_micrograms_gives_nothing_more_nitrogen_than_mass() {
        let prm = Params::default();
        let dice = |t: u64, k: u64, n: i64| (kin::dither(7, t, k) as i64) % n;
        let mut char_took_the_place = 0;
        for t in 0..400_000u64 {
            let mut d = [0i64; POOLS];
            for k in [LIT_M, LIT_S, SOM] { d[k] = dice(t, 100 + k as u64, 4) }
            let death = dice(t, 110, 4);
            let burnt = if death > 0 { dice(t, 111, death + 1) } else { 0 };
            let char = Some((PLANT_CHAR, dice(t, 112, 3)));
            let n_of = |k: usize, dm: i64| if dm > 0 { dice(t, 120 + k as u64, dm + 1) } else { 0 };
            let f = Fluxes::new(&d, 0, char, death, burnt, &prm, [300; 2], ON_LITTER_CN, dice(t, 113, 3), n_of, |k| kin::dither(9, t, k));
            let (dry, humus) = f.humus;
            assert!(f.n_growth >= 0 && f.n_growth <= f.growth - dry + humus, "{t}: grown {} with {} of nitrogen, humus {humus} of {dry}", f.growth, f.n_growth);
            assert!(f.n_death - f.n_burnt <= f.humus_dead && f.n_burnt <= f.n_death, "{t}: {} of nitrogen in {} of dead", f.n_death - f.n_burnt, f.humus_dead);
            let eaten = d[LIT_M] + d[LIT_S] + d[SOM];
            assert!(f.respired >= 0, "{t}: {} breathed out", f.respired);
            assert_eq!(eaten + death, (f.growth - dry + humus) + f.humus_dead + f.respired + f.surplus, "{t}: mass");
            assert_eq!(f.n[LIT_M] + f.n[LIT_S] + f.n[SOM] + f.n_death, f.n_growth + (f.n_death - f.n_burnt) + f.surplus, "{t}: nitrogen");
            if humus < dry || f.humus_dead < death - burnt { char_took_the_place += 1 }
        }
        assert!(char_took_the_place > 10_000, "{char_took_the_place}");
    }
}
