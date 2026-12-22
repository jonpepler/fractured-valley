//! The flora: everything about plants that isn't matter, and the growth clock.

use crate::book::{clock_edit, Flows};
use crate::calendar;
use crate::grass::{self, Column};
use fv_core::rng::hash;
use fv_core::sim::Sim;
use fv_core::substance::*;

/// Running totals for checks against the literature (µg, µJ).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub days: u64,
    /// Chemical energy plants stored (from light).
    pub stored: i128,
    pub co2_in: i128,
    pub vapour_out: i128,
    /// Steps undone (not enough light, or an impossible store).
    pub undone: u64,
}

/// What a flora holds: no matter (that is in the cells), only how plants
/// see their own state, and the calendar.
#[derive(Clone, Debug)]
pub struct Flora {
    pub seed: u64,
    /// Days since the flora began; day 0 is `start_doy`.
    pub day: u64,
    pub start_doy: u32,
    pub columns: Vec<Column>,
    /// Days a plant-step covers on the growth clock.
    pub step_days: u32,
    /// Refresh plant light every this many days.
    pub light_every: u32,
    pub tally: Tally,
}

impl Flora {
    pub fn new(sim: &Sim, seed: u64, start_doy: u32) -> Flora {
        Flora { seed, day: 0, start_doy, columns: grass::columns(&sim.world), step_days: 1, light_every: 7, tally: Tally::default() }
    }

    pub fn doy(&self) -> u32 { ((self.start_doy as u64 + self.day) % calendar::DAYS_PER_YEAR as u64) as u32 }

    /// Recomputes each grass cell's daily PAR from the day's beams.
    pub fn refresh_light(&mut self, sim: &mut Sim) {
        sim.sync();
        let beams = calendar::beams(self.doy());
        let w = &sim.world;
        for col in self.columns.iter_mut() {
            col.par_j = if col.has_grass(w) { crate::light::absorbed_j(w, col.grass_at(), &beams) } else { 0 };
        }
    }

    /// Runs `days` plant-days on the growth clock (fine physics held):
    /// every exchange with the air is booked (see [`crate::book`]).
    pub fn grow_days(&mut self, sim: &mut Sim, days: u32) {
        sim.sync();
        let mut left = days;
        while left > 0 {
            let d = self.step_days.min(left);
            if self.day % self.light_every as u64 == 0 { self.refresh_light(sim) }
            self.step(sim, d);
            self.day += d as u64;
            left -= d;
        }
    }

    fn step(&mut self, sim: &mut Sim, days: u32) {
        let doy = self.doy();
        let (seed, day) = (self.seed, self.day);
        for i in 0..self.columns.len() {
            let mut col = self.columns[i];
            let cells = col.cells(&sim.world);
            // Light cap: what the grass absorbed (J → µJ).
            let cap = col.par_j as i128 * days as i128 * 1_000_000;
            match clock_edit(sim, &cells, cap, |w| grass::step_column(w, &mut col, doy, days as i64, seed, day)) {
                Ok(b) => { self.tally.stored += b.stored; self.tally.co2_in += b.flows.co2_in as i128; self.tally.vapour_out += b.flows.vapour_out as i128; self.columns[i] = col }
                Err(_) => self.tally.undone += 1,
            }
        }
        self.spread(sim, days);
        self.tally.days += days as u64;
    }

    /// Clonal spread: a column whose live grass fills its cell sends a
    /// little tissue into a bare neighbour now and then.
    fn spread(&mut self, sim: &mut Sim, days: u32) {
        let (nx, ny) = (sim.world.nx, sim.world.ny);
        let at = |x: usize, y: usize| y * nx + x;
        // Columns are x-fastest over every (x, y) that has ground; build a lookup.
        let mut idx = vec![usize::MAX; nx * ny];
        for (i, c) in self.columns.iter().enumerate() { idx[at(c.x as usize, c.y as usize)] = i }
        let full = sim.world.subs[GRASS as usize].full_mass.0;
        for i in 0..self.columns.len() {
            let c = self.columns[i];
            if c.live < 600 || !c.has_grass(&sim.world) { continue }
            let g = c.grass_at();
            if sim.world.get(g[0], g[1], g[2]).solid_mass().0 < full * 4 / 10 { continue }
            // About once in 8 days per full column: a runner to a neighbour,
            // or (one time in four) seed landing up to 3 cells away.
            let h = hash(self.seed, self.day, i as u64, 0x5eed);
            if h % 8 >= days as u64 { continue }
            let (dx, dy): (i64, i64) = if (h >> 8) % 4 == 0 {
                (((h >> 12) % 7) as i64 - 3, ((h >> 16) % 7) as i64 - 3)
            } else { [(1, 0), (-1, 0), (0, 1), (0, -1)][((h >> 20) % 4) as usize] };
            if dx == 0 && dy == 0 { continue }
            let (x2, y2) = (c.x as i64 + dx, c.y as i64 + dy);
            if x2 < 0 || y2 < 0 || x2 >= nx as i64 || y2 >= ny as i64 { continue }
            let j = idx[at(x2 as usize, y2 as usize)];
            if j == usize::MAX { continue }
            let t = self.columns[j];
            if t.soil == 0 || t.has_grass(&sim.world) { continue }
            let tg = t.grass_at();
            if tg[2] >= sim.world.nz || sim.world.get(tg[0], tg[1], tg[2]).substance != NONE { continue }
            // Only onto ground no more than one cell higher or lower.
            if (t.top as i64 - c.top as i64).abs() > 2 { continue }
            let m = full / 25;
            if clock_edit(sim, &[g, tg], 0, |w| grass::spread(w, g, tg, m)).is_ok() {
                self.columns[j].live = 1_000;
            }
        }
        let _: Flows = Flows::default();
    }

    /// Dry mass of grass shoots in the world, µg.
    pub fn grass_mass(&self, sim: &Sim) -> i64 {
        self.columns.iter().filter(|c| c.has_grass(&sim.world)).map(|c| { let g = c.grass_at(); sim.world.get(g[0], g[1], g[2]).solid_mass().0 }).sum()
    }
    /// Live grass mass, µg.
    pub fn live_grass_mass(&self, sim: &Sim) -> i64 {
        self.columns.iter().filter(|c| c.has_grass(&sim.world)).map(|c| { let g = c.grass_at(); sim.world.get(g[0], g[1], g[2]).solid_mass().0 * c.live as i64 / 1_000 }).sum()
    }
}
