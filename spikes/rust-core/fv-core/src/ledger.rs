//! The books: every joule and every milligram, counted exactly.
//!
//! The identity the tests hold the simulation to:
//!
//! ```text
//! energy now = energy at the start
//!            + what crossed the box's edge (air carrying heat, light from outside, light escaping)
//!            + what commands put in (a match, a torch)
//!            + the work gravity did on falling bodies
//! ```
//!
//! and the same for mass. "Energy" here is every store the simulation has:
//! thermal (with the latent heat in vapour), chemical (what's still
//! burnable), nuclear (decay still to come), radiation in flight, and the
//! motion of bodies. There are no others: a rule that makes or loses energy
//! anywhere shows up as a gap.

use crate::substance::{GASES, GAS_CHEMICAL};
use crate::world::{Tally, World};

/// Totals of every store, at one moment.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub thermal: i128,
    pub chemical: i128,
    pub nuclear: i128,
    /// Mechanical energy of moving bodies plus anything held on them.
    pub bodies: i128,
    pub solid_mass: i128,
    pub water_mass: i128,
    pub gas_mass: [i128; GASES],
}

impl Totals {
    pub fn energy(&self) -> i128 { self.thermal + self.chemical + self.nuclear + self.bodies }
    pub fn mass(&self) -> i128 { self.solid_mass + self.water_mass + self.gas_mass.iter().sum::<i128>() }

    pub fn of(world: &World) -> Totals {
        let mut t = Totals::default();
        for c in &world.cells { t.add(c, &world.subs) }
        t
    }

    /// Count `n` copies of a cell's stores (a sparse pool's kept solids).
    pub fn add_n(&mut self, c: &crate::cell::Cell, subs: &[crate::substance::Substance], n: i128) {
        self.thermal += c.thermal().0 as i128 * n;
        self.chemical += c.chemical(subs).0 as i128 * n;
        self.nuclear += c.nuclear.0 as i128 * n;
        self.solid_mass += c.solid_mass().0 as i128 * n;
        self.water_mass += (c.water.0 + c.ice.0) as i128 * n;
        for k in 0..GASES { self.gas_mass[k] += c.gas[k].0 as i128 * n }
    }

    /// The number of words in [`Totals::words`].
    pub const WORDS: usize = 6 + GASES;
    /// Every store as one word each (for bytes), in a fixed order.
    pub fn words(&self) -> [i128; Totals::WORDS] {
        let mut w = [0i128; Totals::WORDS];
        w[..6].copy_from_slice(&[self.thermal, self.chemical, self.nuclear, self.bodies, self.solid_mass, self.water_mass]);
        w[6..].copy_from_slice(&self.gas_mass);
        w
    }
    /// [`Totals::words`], to change in place.
    pub fn words_mut(&mut self) -> Vec<&mut i128> {
        let mut v = vec![&mut self.thermal, &mut self.chemical, &mut self.nuclear, &mut self.bodies, &mut self.solid_mass, &mut self.water_mass];
        v.extend(self.gas_mass.iter_mut());
        v
    }
    /// [`Totals::words`] back.
    pub fn from_words(w: &[i128; Totals::WORDS]) -> Totals {
        Totals { thermal: w[0], chemical: w[1], nuclear: w[2], bodies: w[3], solid_mass: w[4], water_mass: w[5], gas_mass: core::array::from_fn(|k| w[6 + k]) }
    }

    /// Count one cell's stores (in the grid, or riding a falling piece).
    pub fn add(&mut self, c: &crate::cell::Cell, subs: &[crate::substance::Substance]) {
        self.thermal += c.thermal().0 as i128;
        self.chemical += c.chemical(subs).0 as i128;
        self.nuclear += c.nuclear.0 as i128;
        self.solid_mass += c.solid_mass().0 as i128;
        self.water_mass += (c.water.0 + c.ice.0) as i128;
        for k in 0..GASES { self.gas_mass[k] += c.gas[k].0 as i128 }
    }
}

/// The running account of everything that came in or went out.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Books {
    pub start: Totals,
    /// Energy carried in across the edge by air (negative: out).
    pub edge_energy: i128,
    /// Gas carried in across the edge, per kind.
    pub edge_gas: [i128; GASES],
    /// Radiation arriving from outside (sun, sky).
    pub radiation_in: i128,
    /// Radiation leaving through the edge.
    pub radiation_out: i128,
    /// Energy put in by commands.
    pub commands: i128,
    /// Mass put in by commands (placing things).
    pub commands_mass: i128,
    /// Work done by gravity on bodies (their fall turned into motion, then heat).
    pub gravity_work: i128,
    /// Solid matter (and the water and gas in it) carried out of the box by
    /// falling pieces, and every kind of energy it took with it.
    pub edge_matter_mass: i128,
    pub edge_matter_energy: i128,
    /// A generated world's climate store ([`crate::levels`], generated
    /// mode): coarse air within the tolerance of the background climate
    /// that relaxed into it (its sensible and latent heat, and each gas;
    /// a gas's chemical energy goes with it). Positive: the world lost it.
    pub climate_thermal: i128,
    pub climate_gas: [i128; GASES],
}

/// The largest running total of the books a checkpoint may hold (µJ or
/// µg), either way: 2^92, some 5 × 10^21 J. The books are sums of what a
/// tick moves: the most a world takes in, full sun on the largest box
/// (65 536 cells, 6.5 km a side: 4 × 10^10 W), is 2^92 µJ in some 4 000
/// years of play. It keeps their sums (a dozen terms, a gas's chemical
/// energy at most 2^26 µJ/µg times its mass) within an i128. (A bound on
/// what is read, not a rule of the books.)
pub const MAX_BOOK: i128 = 1 << 92;

impl Books {
    pub fn open(world: &World) -> Books { Books { start: Totals::of(world), ..Books::default() } }

    pub fn record(&mut self, t: &Tally) {
        self.edge_energy += t.energy_in as i128;
        for k in 0..GASES { self.edge_gas[k] += t.gas_in[k] as i128 }
        self.radiation_in += t.radiation_in as i128;
        self.radiation_out += t.radiation_out as i128;
    }

    /// Chemical energy carried across the edge by burnable gas and soot.
    pub fn edge_chemical(&self) -> i128 {
        (0..GASES).map(|k| self.edge_gas[k] * GAS_CHEMICAL[k].0 as i128).sum()
    }

    /// What the energy should be now.
    pub fn expected_energy(&self) -> i128 {
        self.start.energy() + self.edge_energy + self.edge_chemical() + self.radiation_in - self.radiation_out + self.commands + self.gravity_work
            - self.edge_matter_energy - self.climate_thermal - (0..GASES).map(|k| self.climate_gas[k] * GAS_CHEMICAL[k].0 as i128).sum::<i128>()
    }
    pub fn expected_mass(&self) -> i128 { self.start.mass() + self.edge_gas.iter().sum::<i128>() + self.commands_mass - self.edge_matter_mass - self.climate_gas.iter().sum::<i128>() }

    /// The gap between what the stores hold and what the books say: zero, or
    /// something made or lost energy.
    pub fn energy_gap(&self, now: &Totals) -> i128 { now.energy() - self.expected_energy() }
    pub fn mass_gap(&self, now: &Totals) -> i128 { now.mass() - self.expected_mass() }
}
