//! A cell: a 10 cm cube of the world, and everything derived from it.
//!
//! A cell stores only amounts: masses, two energies, decay energy left. Its
//! temperatures, how much room its gas has, how well it conducts, how strong
//! it is: all of these are worked out from the amounts and its substance, so
//! nothing can drift out of step.
//!
//! A cell has **two temperatures**: its solid's and its gas's. A tuft of
//! grass in a flame doesn't share the flame's temperature at once: its blades
//! heat over a second or two through their surface. Dense matter (wood,
//! stone) has so much surface inside its pores that the two stay together.

use crate::substance::*;
use crate::units::*;

/// The solid's parts.
pub const VOLATILE: usize = 0;
pub const CHAR: usize = 1;
pub const MINERAL: usize = 2;

/// An opaque cell's surface layer, per mille of its solid: a tenth of a
/// 10 cm cell, its outer centimetre (about how deep heat reaches into wood in
/// a few minutes); the same centimetre is a larger share of a smaller cell.
pub const SKIN_PERMILLE: i64 = 10_000 / CELL_MM;

/// Which of this cell's + faces are bonded to the neighbour there.
pub const BOND_X: u8 = 1;
pub const BOND_Y: u8 = 2;
pub const BOND_Z: u8 = 4;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Cell {
    /// What the solid here is made of (`substance::NONE` for open air).
    pub substance: u8,
    /// Bonds to the neighbours on the +x, +y and +z sides.
    pub bonds: u8,
    /// The solid, by part: [volatile, char, mineral].
    pub solid: [Mass; 3],
    /// Liquid water: held in the solid's pores, or, in a cell with no solid
    /// (`substance::NONE`), lying in its bottom as open water (a puddle, a
    /// pool), filling `water / 1 kg` of the cell.
    pub water: Mass,
    /// Frozen water: in a solid's pores (frozen ground, frost on grass), or,
    /// in a cell with no solid, a frozen puddle or pond. Its heat is in the
    /// same stores as liquid water's (at ice's own specific heat), and the
    /// heat it gave up freezing beyond that is booked as chemical energy
    /// ([`ice_chemical`]).
    pub ice: Mass,
    /// The gas space: see [`Gas`].
    pub gas: [Mass; GASES],
    /// The gas's thermal energy above absolute zero, plus the latent heat
    /// held by its vapour (so condensing vapour warms the gas without
    /// changing this number).
    pub energy: Energy,
    /// The solid's (and its water's) thermal energy above absolute zero. For
    /// an opaque cell this is its core, below the surface layer.
    pub solid_energy: Energy,
    /// An opaque cell's surface layer (its outer centimetre): what sunlight,
    /// flames and air touch. Wood is an insulator, so a log's surface can
    /// char and glow while its core stays cool. Zero for airy cells.
    pub skin: Energy,
    /// Radioactive decay energy still to come.
    pub nuclear: Energy,
    /// A flame's light still to be sent this tick: set where gas burns with
    /// a flame, sent out by radiation the same tick, so always zero between
    /// ticks (not part of the saved or shared state). Held in the gas's energy.
    pub flame: Energy,
    /// A flame burnt in this cell's gas last tick. A flame holds itself up:
    /// its sheet is far hotter than the cell's average gas, so it lights
    /// the gas it meets next tick without a hot neighbour (see
    /// `chem::lights`). Saved and shared like the stores.
    pub lit: bool,
    /// The plant tissue here (grass, leaves) is alive. Set and cleared by
    /// whoever grows it (fv-plants, the generator); the engine itself knows
    /// nothing of life, so off unless told, and lost when the tissue falls.
    /// Kept in the same saved byte as `lit` ([`Cell::marks`]).
    pub living: bool,
    /// The skin of the body here has slipped, so it no longer holds water in
    /// (see [`crate::hide`]). Set by whoever rots it (fv-rot). Kept in the
    /// marks byte too.
    pub slipped: bool,
    /// The reaction has boiled water from the hide here since hides were last
    /// dried ([`crate::hide`]). Kept in the marks byte too.
    pub steamed: bool,
    /// A held flame (`sim::Command::Heat`) touches it this tick: a pilot for
    /// the reaction (bug 94). Set by the command, read and cleared by the
    /// reaction the same tick, and swept by the sim at the tick's end, so it
    /// is never saved or hashed (always clear between ticks).
    pub held_flame: bool,
    /// How much of the cell a living body fills, in sixteenths (0: nobody
    /// there, to [`FILLED_MOST`]): so much less room for gas
    /// ([`Cell::gas_volume_ml`]). It says that somebody is in the way of the
    /// air, not that there is matter: that is the body's (fv-body, which sets
    /// it by [`crate::world::World::fill`]). Kept in the marks byte's upper
    /// half.
    pub filled: u8,
    /// How far a flame front has worked into this cell's fine fuel, out of
    /// `FRONT_FULL` (zero: untouched; full: all of it reached). A 10 cm tuft doesn't
    /// catch at once: flame touching one side lights it a few cm at a time,
    /// and only the reached share burns (see `transport` and `chem`).
    pub front: u16,
    /// The fine fuel's volatile matter when its front first appeared, as a
    /// share of a full cell's out of `FRONT_FULL` (zero: no front). A fuel
    /// bed burns away in the same residence time whatever it held when it
    /// caught, so a scrap of grass burns at a scrap's rate and a tuft at a
    /// tuft's, each to the end (see `chem::pyrolysis_rate`).
    pub caught: u16,
}

/// A fine-fuel cell the flame front has fully reached.
pub const FRONT_FULL: u16 = u16::MAX;

/// The bits of a cell's saved marks byte ([`Cell::marks`]).
pub const LIT_BIT: u8 = 1;
pub const LIVING_BIT: u8 = 2;
pub const SLIPPED_BIT: u8 = 4;
pub const STEAMED_BIT: u8 = 8;
/// [`Cell::held_flame`]: only ever set inside a tick (never saved), so it is
/// past the saved byte, in the word a half-done tick's cells carry their
/// marks in: to fv-gpu, and to a peer that shares it ([`Cell::marks_word`]).
pub const HELD_FLAME_BIT: u32 = 256;
/// Where in it [`Cell::filled`] starts: its upper four bits.
pub const FILLED_SHIFT: u32 = 4;
/// What [`Cell::filled`] counts in, and the most it may be: a body never
/// takes all of a cell's air, or what was left would have nowhere to be.
pub const FILLED_PARTS: i64 = 16;
pub const FILLED_MOST: u8 = 15;
/// The most a body may fill of a cell that wind still blows through: a
/// sliver, a small bird. The rest stand in its way ([`Cell::shut`]).
pub const FILLED_SLIVER: u8 = 1;

impl Cell {
    /// Its marks as one byte, for saves, hashes and fv-gpu: [`LIT_BIT`],
    /// [`LIVING_BIT`], [`SLIPPED_BIT`], [`STEAMED_BIT`], and
    /// [`Cell::filled`] from [`FILLED_SHIFT`] up (zero in a save from before
    /// 29 Dec 2026).
    #[inline]
    pub fn marks(&self) -> u8 { self.lit as u8 * LIT_BIT | self.living as u8 * LIVING_BIT | self.slipped as u8 * SLIPPED_BIT | self.steamed as u8 * STEAMED_BIT | self.filled.min(FILLED_MOST) << FILLED_SHIFT }
    /// Sets them from such a byte.
    #[inline]
    pub fn set_marks(&mut self, m: u8) { self.lit = m & LIT_BIT != 0; self.living = m & LIVING_BIT != 0; self.slipped = m & SLIPPED_BIT != 0; self.steamed = m & STEAMED_BIT != 0; self.filled = m >> FILLED_SHIFT }
    /// The marks as they are within a tick (fv-gpu, a tick shared between
    /// peers): the saved byte, and [`HELD_FLAME_BIT`].
    #[inline]
    pub fn marks_word(&self) -> u32 { self.marks() as u32 | self.held_flame as u32 * HELD_FLAME_BIT }
    /// Sets them from such a word.
    #[inline]
    pub fn set_marks_word(&mut self, m: u32) { self.set_marks(m as u8); self.held_flame = m & HELD_FLAME_BIT != 0 }
    pub fn solid_mass(&self) -> Mass { self.solid[0] + self.solid[1] + self.solid[2] }
    pub fn gas_mass(&self) -> Mass { self.gas.iter().copied().sum() }
    pub fn has_solid(&self) -> bool { self.solid_mass().0 > 0 || self.water.0 > 0 || self.ice.0 > 0 }

    /// Water with no solid holding it, liquid or frozen: a puddle or pool
    /// lying in the bottom of the cell, or its ice. Its heat, light and
    /// evaporation are the water's own (it is the same `water` a wet log
    /// holds, in a different place).
    pub fn open_water(&self) -> bool { self.substance == NONE && (self.water.0 > 0 || self.ice.0 > 0) }

    /// How deep open water stands in this cell, out of 2¹⁶ of the cell's
    /// height (1 g per mL fills the cell; 1 mm is 10 g on a 10 cm cell). Zero for
    /// water held in a solid.
    pub fn water_depth_q16(&self) -> i64 {
        if !self.open_water() { return 0 }
        div_i128((self.water.0 + self.ice.0) as i128 * 65_536, WATER_PER_CELL.0 as i128).min(65_536) as i64
    }

    pub fn gas_capacity(&self) -> HeatCapacity {
        let mut c = HeatCapacity::ZERO;
        for k in 0..GASES { c += self.gas[k] * GAS_SPECIFIC_HEAT[k] }
        c
    }

    pub fn solid_capacity(&self, subs: &[Substance]) -> HeatCapacity {
        let s = &subs[self.substance as usize];
        let c = (self.solid[VOLATILE] + self.solid[MINERAL]) * s.specific_heat + self.solid[CHAR] * CHAR_SPECIFIC_HEAT + self.water * WATER_SPECIFIC_HEAT;
        // (Asked for many times a cell a tick, and nearly always with no ice.)
        if self.ice.0 == 0 { c } else { c + self.ice * ICE_SPECIFIC_HEAT }
    }

    /// Heat capacity of everything in the cell.
    pub fn heat_capacity(&self, subs: &[Substance]) -> HeatCapacity { self.gas_capacity() + self.solid_capacity(subs) }

    /// The latent heat held by the vapour.
    pub fn latent(&self) -> Energy { self.gas[Gas::Vapour as usize] * LATENT_HEAT_VAPOUR }

    /// Heat capacity of a solid's surface layer: what a fire heats first and
    /// what has to reach ignition. A dense solid's outer tenth; for fine fuel
    /// (twigs, grass) the share Rothermel's effective heating number gives,
    /// exp(−138/σ) with σ in 1/ft: about half of 6 mm twigs, nearly all of a
    /// grass blade (Rothermel 1972).
    pub fn skin_capacity(&self, subs: &[Substance]) -> HeatCapacity { self.skin_given(subs, self.opaque(subs), || self.solid_capacity(subs)) }

    /// [`Cell::skin_capacity`], given whether the cell is opaque and (only
    /// worked out when needed) its solid's capacity: callers that already
    /// have them don't work them out twice.
    #[inline]
    fn skin_given(&self, subs: &[Substance], opaque: bool, solid: impl FnOnce() -> HeatCapacity) -> HeatCapacity {
        // A dense solid (not fine fuel) left thin enough to let air through
        // (under 5 % of the cell: 5 mm of wood) is thinner than its own
        // surface layer: it keeps a dense solid's (bug 33: at the fine-fuel
        // rule its layer was 0.1 % of it, and each ray moved it tens of K).
        if opaque || !subs[self.substance as usize].permeable { return HeatCapacity(solid().0 * SKIN_PERMILLE / 1000) }
        let sigma = subs[self.substance as usize].surface_per_volume;
        if sigma <= 0 || self.solid_mass().0 == 0 { return HeatCapacity::ZERO }
        let e = crate::tables::tables().heating_permille[(sigma as usize).min(crate::tables::MAX_SIGMA)];
        HeatCapacity(solid().0 * e / 1000)
    }

    /// Heat capacity of the solid below the surface layer.
    pub fn core_capacity(&self, subs: &[Substance]) -> HeatCapacity {
        let solid = self.solid_capacity(subs);
        solid - self.skin_given(subs, self.opaque(subs), || solid)
    }

    /// The temperature of an opaque cell's surface (its solid's, for airy cells).
    pub fn surface_temperature(&self, subs: &[Substance]) -> Temperature { self.surface_given(subs, self.opaque(subs)) }

    #[inline]
    fn surface_given(&self, subs: &[Substance], opaque: bool) -> Temperature {
        let c = self.skin_given(subs, opaque, || self.solid_capacity(subs));
        if c.0 <= 0 { return self.solid_temperature(subs) }
        self.skin / c
    }

    pub fn gas_temperature(&self) -> Temperature {
        let c = self.gas_capacity();
        if c.0 <= 0 { return Temperature(0) }
        (self.energy - self.latent()) / c
    }

    /// The solid's temperature (an opaque cell's core).
    pub fn solid_temperature(&self, subs: &[Substance]) -> Temperature {
        let c = self.core_capacity(subs);
        if c.0 <= 0 { return self.gas_temperature() }
        self.solid_energy / c
    }

    /// The temperature that matters to the outside: an opaque cell's
    /// surface is its solid; an airy cell is mostly its gas.
    pub fn temperature(&self, subs: &[Substance]) -> Temperature {
        if self.opaque(subs) { return self.surface_given(subs, true) }
        // `gas_temperature`, with the gas's capacity worked out once.
        let c = self.gas_capacity();
        if c.0 == 0 { return self.solid_temperature(subs) }
        if c.0 < 0 { return Temperature(0) }
        (self.energy - self.latent()) / c
    }

    /// All thermal energy (gas, solid core and surface).
    pub fn thermal(&self) -> Energy { self.energy + self.solid_energy + self.skin }

    /// The store that surface heat goes into: an opaque cell's surface layer,
    /// an airy cell's solid if it has one, else its gas.
    pub fn surface_store(&mut self, subs: &[Substance]) -> &mut Energy {
        if self.skin_capacity(subs).0 > 0 { return &mut self.skin }
        if self.has_solid() { return &mut self.solid_energy }
        &mut self.energy
    }

    /// Chemical energy stored here: what burning everything burnable would release.
    pub fn chemical(&self, subs: &[Substance]) -> Energy {
        let s = &subs[self.substance as usize];
        let mut e = self.solid[VOLATILE] * s.volatile_chemical + self.solid[CHAR] * CHAR_CHEMICAL;
        if self.ice.0 != 0 { e += ice_chemical(self.ice) }
        for k in 0..GASES { e += self.gas[k] * GAS_CHEMICAL[k] }
        e
    }

    /// How full of solid the cell is, out of 2³²: 0 for air, near 1 for stone.
    pub fn solid_share(&self, subs: &[Substance]) -> Fraction {
        let s = &subs[self.substance as usize];
        if s.full_mass.0 == 0 { return Fraction::ZERO }
        // The solid fills (1 − porosity) of the cell when complete; burning away shrinks it.
        let filled = (Fraction::ONE.0 - s.porosity.0) as i128;
        let share = div_i128(filled * self.solid_mass().0.max(0) as i128, s.full_mass.0 as i128);
        Fraction(share.clamp(0, Fraction::ONE.0 as i128) as u64)
    }

    /// The most water the cell can hold: its pores full (the cell less its
    /// solid), or the whole cell for open water.
    pub fn water_capacity(&self, subs: &[Substance]) -> Mass {
        let ml = CELL_VOLUME_ML - self.solid_share(subs).of(CELL_VOLUME_ML);
        Mass(WATER_PER_CELL.0 / CELL_VOLUME_ML * ml)
    }

    /// Room for gas, in millilitres: what its matter leaves
    /// ([`Cell::open_volume_ml`]) less what a living body fills. Whoever is
    /// there, a sixteenth of a cell stays open if there was that much (so no
    /// cell that carried air stops carrying it).
    pub fn gas_volume_ml(&self, subs: &[Substance]) -> i64 {
        Cell::beside_body(self.open_volume_ml(subs), self.filled)
    }

    /// What a body that fills `filled` of a cell leaves of the `open` mL its matter leaves.
    pub fn beside_body(open: i64, filled: u8) -> i64 {
        if filled == 0 { return open }
        (open - CELL_VOLUME_ML * filled as i64 / FILLED_PARTS).max(open.min(CELL_VOLUME_ML / FILLED_PARTS))
    }

    /// Whether a body standing here keeps the wind out: air goes round it, as
    /// round a post, and mixes and evens out its pressure with what is left
    /// in the cell as with any other. (Carried through, it brought as much
    /// air in as into an open cell, and packed it there: eight times too dense
    /// round a man in a draught of 0.5 m/s.)
    pub fn shut(&self) -> bool { self.filled > FILLED_SLIVER }

    /// Room for gas with nobody in the cell, in millilitres.
    pub fn open_volume_ml(&self, subs: &[Substance]) -> i64 {
        // Open water takes its own room (1 mL a gram; its ice too, not the
        // 1.09 mL a gram ice takes, so a full cell's pond stays in its
        // cell); water in a solid sits in its pores.
        let water_ml = if self.open_water() { ((self.water.0 + self.ice.0) / 1_000_000).min(CELL_VOLUME_ML) } else { 0 };
        CELL_VOLUME_ML - self.solid_share(subs).of(CELL_VOLUME_ML) - water_ml
    }

    /// Whether air can blow through this cell (open air, grass, leaves).
    pub fn permeable(&self, subs: &[Substance]) -> bool {
        let s = &subs[self.substance as usize];
        s.permeable || self.solid_share(subs).0 < Fraction::ONE.0 / 20
    }

    /// Whether light stops at this cell's surface (it doesn't pass through
    /// the way it passes through air).
    pub fn opaque(&self, subs: &[Substance]) -> bool { !self.permeable(subs) }

    /// The surface per volume (1/m) light and the heat soaking in see: the
    /// substance's, but a dense solid thin enough to let air through (under
    /// 5 % of the cell) has at least that of a slab that thin (5 mm at 10 cm:
    /// two faces, 2/t), not of the lump its σ stands for (bug 74).
    #[inline]
    pub fn sigma_seen(&self, subs: &[Substance]) -> i64 {
        let s = &subs[self.substance as usize];
        if s.permeable || s.surface_per_volume == 0 || self.opaque(subs) { s.surface_per_volume } else { s.surface_per_volume.max(40_000 / CELL_MM) }
    }

    /// Surface between solid and gas inside the cell, in mm² (σ × solid
    /// volume): grass ~14 000 mm² per tuft.
    pub fn inner_surface_mm2(&self, subs: &[Substance]) -> i64 {
        let s = &subs[self.substance as usize];
        // σ [1/m] × share × V: with V in mm³ (10⁻⁹ m³), σ·share·V / 1 000
        // mm². (In mL, a share under a thousandth, a tuft or a burnt-down
        // stem, rounded to no surface at all: its core and surface never
        // exchanged heat, WO31 bugs 18 and 20.)
        s.surface_per_volume * self.solid_share(subs).of(CELL_VOLUME_ML * 1_000) / 1_000
    }

    /// How intact the solid is, out of 1000: what's left of the part that
    /// carries its strength. In wood that's the fibre (the volatile part);
    /// charcoal holds ~2 % as well in tension and ash nothing. In rock or
    /// brick it's the mineral itself.
    pub fn integrity_permille(&self, subs: &[Substance]) -> i64 {
        let s = &subs[self.substance as usize];
        if s.full_mass.0 == 0 { return 0 }
        let mineral_matter = s.composition[MINERAL] >= 500;
        let weigh = |m: [i64; 3]| -> i64 {
            if mineral_matter { return m[MINERAL] }
            m[VOLATILE] + m[CHAR] / 50
        };
        let full = weigh([s.full_mass.0 * s.composition[0] / 1000, s.full_mass.0 * s.composition[1] / 1000, s.full_mass.0 * s.composition[2] / 1000]);
        if full <= 0 { return 0 }
        (weigh([self.solid[0].0, self.solid[1].0, self.solid[2].0]) * 1000 / full).clamp(0, 1000)
    }

    /// Set both energies from one temperature.
    pub fn set_temperature(&mut self, t: Temperature, subs: &[Substance]) {
        self.energy = self.gas_capacity() * t + self.latent();
        self.skin = self.skin_capacity(subs) * t;
        self.solid_energy = self.core_capacity(subs) * t;
    }

    /// A cell of open air at the given temperature.
    pub fn air(t: Temperature, subs: &[Substance]) -> Cell {
        let mut c = Cell { gas: FRESH_AIR, ..Cell::default() };
        c.set_temperature(t, subs);
        c
    }

    /// A cell of open water `depth_mm` deep (a puddle; `CELL_MM` fills it),
    /// with fresh air above it, all at `t`.
    pub fn puddle(depth_mm: i64, t: Temperature, subs: &[Substance]) -> Cell { Cell::puddle_um(depth_mm * 1_000, t, subs) }

    /// The same, `depth_um` micrometres deep (a thin film of water).
    pub fn puddle_um(depth_um: i64, t: Temperature, subs: &[Substance]) -> Cell {
        let mut c = Cell { water: Mass((WATER_PER_CELL.0 as i128 * depth_um.clamp(0, CELL_MM * 1_000) as i128 / (CELL_MM * 1_000) as i128) as i64), ..Cell::default() };
        let vol = c.gas_volume_ml(subs);
        for k in 0..GASES { c.gas[k] = Mass(FRESH_AIR[k].0 * vol / CELL_VOLUME_ML) }
        c.set_temperature(t, subs);
        c
    }

    /// A cell of a substance with the given moisture, filled `share`
    /// (out of 1000) and the rest of its pores holding fresh air, at `t`.
    pub fn solid_of(substance: u8, share_permille: i64, moisture_permille: i64, t: Temperature, subs: &[Substance]) -> Cell {
        let s = &subs[substance as usize];
        let mut c = Cell { substance, ..Cell::default() };
        let mass = s.full_mass.0 * share_permille / 1000;
        c.solid = [Mass(mass * s.composition[0] / 1000), Mass(mass * s.composition[1] / 1000), Mass(mass * s.composition[2] / 1000)];
        // An airy cell's water (grass, leaves, kindling, moss) can be no more
        // than the room its solids leave, 1 g a mL (`water_capacity`): a
        // valley's grass at any per mille (bug 102: at i32::MAX ‰ a 5 g tuft
        // held 10.7 tonnes, and its surface layer's heat capacity overflowed).
        // Every moisture a scene, tool or page asks for (0 to moss's 8 000 ‰)
        // is far within it: grass's pores take 197 600 ‰ of its mass.
        // (A dense solid keeps what it is given: `world::unsound`.)
        let water = mass as i128 * moisture_permille as i128 / 1000;
        let water = if s.permeable && substance != NONE { water.min(c.water_capacity(subs).0 as i128) } else { water };
        c.water = Mass(water.clamp(i64::MIN as i128, i64::MAX as i128) as i64);
        let vol = c.gas_volume_ml(subs);
        for k in 0..GASES { c.gas[k] = Mass(FRESH_AIR[k].0 * vol / CELL_VOLUME_ML) }
        // Dense matter's decay energy is part of the substance.
        c.nuclear = Mass(mass) * s.nuclear;
        c.set_temperature(t, subs);
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The helpers as first written (each working everything out afresh).
    fn skin_ref(c: &Cell, subs: &[Substance]) -> HeatCapacity {
        if c.opaque(subs) || !subs[c.substance as usize].permeable { return HeatCapacity(c.solid_capacity(subs).0 * SKIN_PERMILLE / 1000) }
        let sigma = subs[c.substance as usize].surface_per_volume;
        if sigma <= 0 || c.solid_mass().0 == 0 { return HeatCapacity::ZERO }
        let e = crate::tables::tables().heating_permille[(sigma as usize).min(crate::tables::MAX_SIGMA)];
        HeatCapacity(c.solid_capacity(subs).0 * e / 1000)
    }
    fn solid_t_ref(c: &Cell, subs: &[Substance]) -> Temperature {
        let cc = c.solid_capacity(subs) - skin_ref(c, subs);
        if cc.0 <= 0 { return c.gas_temperature() }
        c.solid_energy / cc
    }
    fn t_ref(c: &Cell, subs: &[Substance]) -> Temperature {
        if c.opaque(subs) {
            let k = skin_ref(c, subs);
            return if k.0 <= 0 { solid_t_ref(c, subs) } else { c.skin / k };
        }
        if c.gas_capacity().0 == 0 { return solid_t_ref(c, subs) }
        c.gas_temperature()
    }

    #[test]
    fn derived_quantities_match_the_plain_formulas() {
        let subs = table();
        let mut r = 0x2545_f491_4f6c_dd1du64;
        let mut next = move |m: u64| { r ^= r << 13; r ^= r >> 7; r ^= r << 17; if m == 0 { r } else { r % m } };
        for _ in 0..200_000 {
            let s = next(subs.len() as u64) as u8;
            let share = [0, 1, 50, 500, 1000, 1500][next(6) as usize];
            let mut c = Cell::solid_of(s, share, next(400) as i64, Temperature(next(3_000_000) as i64), &subs);
            if next(4) == 0 { c.gas = [Mass::ZERO; GASES] }
            if next(4) == 0 { c.solid[next(3) as usize] = Mass::ZERO }
            if next(8) == 0 { c.water = Mass(next(2_000_000_000) as i64) }
            c.energy = Energy(next(1 << 50) as i64 - (1 << 40));
            c.solid_energy = Energy(next(1 << 52) as i64);
            c.skin = Energy(next(1 << 50) as i64);
            assert_eq!(c.skin_capacity(&subs), skin_ref(&c, &subs));
            assert_eq!(c.core_capacity(&subs), c.solid_capacity(&subs) - skin_ref(&c, &subs));
            assert_eq!(c.solid_temperature(&subs), solid_t_ref(&c, &subs));
            assert_eq!(c.temperature(&subs), t_ref(&c, &subs));
            let sk = skin_ref(&c, &subs);
            assert_eq!(c.surface_temperature(&subs), if sk.0 <= 0 { solid_t_ref(&c, &subs) } else { c.skin / sk });
        }
    }
}
