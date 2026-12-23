//! Metamorphic checks (the lead's ask, 22 Dec): the same world reached two
//! ways must behave the same, beyond what the difference explains. These
//! catch bugs per-tick invariants can't (a cache built at start, a cell
//! that never wakes).
//!
//! Placement: a cell present from `Sim::new` (A) against the same cell put
//! in with the sandbox's `put_box` after `k` ticks (B), both then exposed
//! for `n` ticks. The cell's surface (or solid) temperature, tick by tick,
//! must agree within [`PLACE_TOL_MK`] plus 10 % of the larger rise. The
//! engine worker's tick-0 twig (no sun for 60 ticks when present from the
//! start, 685 K in 2 ticks when placed after 2) is this check's first case.

use crate::Rng;
use fv_core::cell::Cell;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::Temperature;
use fv_wasm::sandbox::Sandbox;

/// 5 K: what a couple of ticks' head start can explain for a cell in the
/// same sun and air (the twig bug differed by ~400 K).
pub const PLACE_TOL_MK: i64 = 5_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement { pub n: u16, pub seed: u32, pub at: [u16; 3], pub substance: u8, pub k: u16, pub ticks: u16,
    /// The cell's solid in mg (0: a full cell, as `put_box` makes; else a
    /// dry piece that small, like the engine's 1 g twig).
    pub mg: u32 }

impl Placement {
    pub fn text(&self) -> String {
        format!("meta-place {} {} {} {} {} {} {} {} {}", self.n, self.seed, self.at[0], self.at[1], self.at[2], self.substance, self.k, self.ticks, self.mg)
    }
    pub fn parse(s: &str) -> Option<Placement> {
        let w: Vec<u32> = s.strip_prefix("meta-place ")?.split_whitespace().filter_map(|v| v.parse().ok()).collect();
        (w.len() == 9).then(|| Placement { n: w[0] as u16, seed: w[1], at: [w[2] as u16, w[3] as u16, w[4] as u16], substance: w[5] as u8, k: w[6] as u16, ticks: w[7] as u16, mg: w[8] })
    }
}

/// A placement case from a seed: a fuel or ground cell on the grass (z 5)
/// or in its place (z 4), at an edge 45 % of the time.
pub fn gen_placement(seed: u64) -> Placement {
    let mut r = Rng::new(seed ^ 0x3e7a);
    let n = r.pick(&[8u16, 16, 24]);
    let c = |r: &mut Rng| if r.chance(450) { r.pick(&[0, 1, n as i64 - 2, n as i64 - 1]) as u16 } else { r.range(2, n as i64 - 3) as u16 };
    Placement { n, seed: r.range(1, 1 << 20) as u32, at: [c(&mut r), c(&mut r), r.pick(&[4u16, 5])], substance: r.pick(&[WOOD, KINDLING, LEAVES, GRASS, SOIL, STONE]), k: r.pick(&[1u16, 2, 5, 20]), ticks: 60, mg: r.pick(&[0, 0, 100, 1_000, 10_000]) }
}

fn moisture(substance: u8) -> i64 { match substance { SOIL => 150, GRASS => 900, LEAVES => 1400, WOOD => 120, KINDLING => 80, BRICK => 10, MORTAR => 20, STONE => 2, _ => 0 } }

fn temp_of(s: &Sandbox, at: [u16; 3]) -> i64 {
    let w = &s.sim().world;
    let c = w.get(at[0] as usize, at[1] as usize, at[2] as usize);
    if c.substance == NONE { return c.gas_temperature().0 }
    c.surface_temperature(&w.subs).0.max(c.solid_temperature(&w.subs).0)
}

/// Run both ways. Err(detail) when they disagree.
pub fn check_placement(p: &Placement) -> Result<(), String> {
    let n = p.n as usize;
    let base = fv_wasm::sandbox::flat(n, n, 16, p.seed as u64);
    let subs = base.subs.clone();
    let [x, y, z] = [p.at[0] as usize, p.at[1] as usize, p.at[2] as usize];
    let piece = piece_of(p.substance, p.mg, &subs);
    // A: present from Sim::new.
    let mut wa = base.clone();
    wa.set(x, y, z, piece);
    let mut a = Sandbox::from_sim(Sim::new(wa, Sky::afternoon()));
    // B: put in after k ticks, booked exactly as Command::Put books an edit.
    let mut b = Sandbox::from_sim(Sim::new(base, Sky::afternoon()));
    b.step(p.k as u32);
    {
        let sim = b.sim_mut();
        sim.sync();
        let old = *sim.world.get(x, y, z);
        let (mut before, mut after) = (fv_core::ledger::Totals::default(), fv_core::ledger::Totals::default());
        before.add(&old, &subs);
        after.add(&piece, &subs);
        sim.books.commands += after.energy() - before.energy();
        sim.books.commands_mass += after.mass() - before.mass();
        sim.world.set(x, y, z, piece);
    }
    let (mut ra, mut rb, mut worst) = (0i64, 0i64, (0i64, 0u16, 0i64, 0i64));
    let (a0, b0) = (temp_of(&a, p.at), temp_of(&b, p.at));
    for i in 1..=p.ticks {
        a.step(1);
        b.step(1);
        // Each arm must also keep every per-tick invariant.
        let o = crate::Opts { every_tick: true, floats: false, threads: 0 };
        if let Some((k, d)) = crate::check(&a, &o) { return Err(format!("{}: arm A (present from tick 0) broke {k} at tick +{i}: {}", p.text(), d.chars().take(300).collect::<String>())) }
        if let Some((k, d)) = crate::check(&b, &o) { return Err(format!("{}: arm B (put at tick {}) broke {k} at tick +{i}: {}", p.text(), p.k, d.chars().take(300).collect::<String>())) }
        let (ta, tb) = (temp_of(&a, p.at), temp_of(&b, p.at));
        ra = ra.max((ta - a0).abs());
        rb = rb.max((tb - b0).abs());
        let d = (ta - tb).abs();
        if d > worst.0 { worst = (d, i, ta, tb) }
    }
    let tol = PLACE_TOL_MK + ra.max(rb) / 10;
    if worst.0 > tol {
        return Err(format!("{}: present from tick 0 vs put at tick {}: {} at tick +{}: {:.1} °C vs {:.1} °C (rise {:.1} K vs {:.1} K; tolerance {:.1} K)",
            p.text(), p.k, subs[p.substance as usize].name, worst.1, (worst.2 - 273_150) as f64 / 1e3, (worst.3 - 273_150) as f64 / 1e3, ra as f64 / 1e3, rb as f64 / 1e3, tol as f64 / 1e3));
    }
    Ok(())
}

/// The piece: what Command::Put makes (a full cell, `mg` 0), or a dry piece
/// of `mg` (each solid part scaled), at 15 °C.
fn piece_of(substance: u8, mg: u32, subs: &[Substance]) -> Cell {
    let t = Temperature(288_150);
    let mut c = Cell::solid_of(substance, 1000, if mg == 0 { moisture(substance) } else { 0 }, t, subs);
    if mg > 0 {
        let total = c.solid_mass().0.max(1) as i128;
        let want = mg as i128 * 1_000;
        for m in c.solid.iter_mut() { m.0 = (m.0 as i128 * want / total) as i64 }
        c.water.0 = 0;
        c.set_temperature(t, subs);
    }
    c
}

/// How the second arm of a spatial check differs from the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Twin {
    /// Control: the same place, another world seed (the noise floor).
    Seed,
    /// Moved one whole brick (8 cells) along x, both far from the edges.
    Shift,
    /// Mirrored in x: the place, the sun and the wind together.
    Mirror,
}

/// A piece on open ground, seen twice ([`Twin`]). Returns the mean surface
/// temperature (mK) of each arm over the ticks, or the invariant one broke.
pub fn twin_means(n: u16, seed: u32, at: [u16; 3], substance: u8, mg: u32, twin: Twin, ticks: u16) -> Result<(i64, i64), String> {
    let arm = |second: bool| -> Result<i64, String> {
        let world_seed = if second && twin == Twin::Seed { seed as u64 ^ 0x5eed } else { seed as u64 };
        let mut w = fv_wasm::sandbox::flat(n as usize, n as usize, 16, world_seed);
        let mut at = at;
        let mut sky = Sky::afternoon();
        let flip = second && twin == Twin::Mirror;
        if second && twin == Twin::Shift { at[0] += 8 }
        if flip { at[0] = w.nx as u16 - 1 - at[0]; sky.sun_dir[0] = -sky.sun_dir[0]; sky.moon_dir[0] = -sky.moon_dir[0] }
        let piece = piece_of(substance, mg, &w.subs.clone());
        w.set(at[0] as usize, at[1] as usize, at[2] as usize, piece);
        let mut sim = Sim::new(w, sky);
        if flip { sim.flow.wind_mean[0] = -sim.flow.wind_mean[0] }
        let mut s = Sandbox::from_sim(sim);
        let mut sum = 0i64;
        for i in 1..=ticks {
            s.step(1);
            let o = crate::Opts { every_tick: true, floats: false, threads: 0 };
            if let Some((k, d)) = crate::check(&s, &o) { return Err(format!("{} arm broke {k} at tick {i}: {}", if second { "second" } else { "first" }, d.chars().take(300).collect::<String>())) }
            sum += temp_of(&s, at);
        }
        Ok(sum / ticks as i64)
    };
    Ok((arm(false)?, arm(true)?))
}
