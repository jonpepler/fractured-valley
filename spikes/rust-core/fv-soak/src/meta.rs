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

/// A sandbox whose phase clock says nothing when it is dropped (each world's
/// line would bury the round's own summary).
struct Quiet(Sandbox);
impl std::ops::Deref for Quiet { type Target = Sandbox; fn deref(&self) -> &Sandbox { &self.0 } }
impl std::ops::DerefMut for Quiet { fn deref_mut(&mut self) -> &mut Sandbox { &mut self.0 } }
impl Drop for Quiet {
    fn drop(&mut self) {
        #[cfg(feature = "phase-timing")]
        { self.0.sim_mut().clock.ticks = 0; }
    }
}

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
    let mut a = Quiet(Sandbox::from_sim(Sim::new(wa, Sky::afternoon())));
    // B: put in after k ticks, booked exactly as Command::Put books an edit.
    let mut b = Quiet(Sandbox::from_sim(Sim::new(base, Sky::afternoon())));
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
        let o = crate::Opts { every_tick: true, floats: false, threads: 0, timed: true };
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
    /// The same, in y (fires only).
    MirrorY,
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
        let mut s = Quiet(Sandbox::from_sim(sim));
        let mut sum = 0i64;
        for i in 1..=ticks {
            s.step(1);
            let o = crate::Opts { every_tick: true, floats: false, threads: 0, timed: true };
            if let Some((k, d)) = crate::check(&s, &o) { return Err(format!("{} arm broke {k} at tick {i}: {}", if second { "second" } else { "first" }, d.chars().take(300).collect::<String>())) }
            sum += temp_of(&s, at);
        }
        Ok(sum / ticks as i64)
    };
    Ok((arm(false)?, arm(true)?))
}

/// A 7 × 7 bed of dry kindling on open ground, lit at one cell by a held
/// 500 J flame, seen twice ([`Twin`], but not Shift). Returns the kindling
/// burnt (mg of volatile matter gone from the box) in each arm. The signal
/// is grams, so unlike [`twin_means`] one arm's bias stands well clear.
pub fn twin_fire(n: u16, seed: u32, corner: [u16; 2], light: [u16; 2], hold: u16, ticks: u16, twin: Twin) -> Result<(i64, i64), String> {
    let arm = |second: bool| -> Result<i64, String> {
        let world_seed = if second && twin == Twin::Seed { seed as u64 ^ 0x5eed } else { seed as u64 };
        let mut w = fv_wasm::sandbox::flat(n as usize, n as usize, 16, world_seed);
        let subs = w.subs.clone();
        let (nx, ny) = (w.nx, w.ny);
        let (fx, fy) = (second && twin == Twin::Mirror, second && twin == Twin::MirrorY);
        let place = |x: u16, y: u16| (if fx { nx - 1 - x as usize } else { x as usize }, if fy { ny - 1 - y as usize } else { y as usize });
        for j in 0..7 { for i in 0..7 { let (x, y) = place(corner[0] + i, corner[1] + j); w.set(x, y, 5, piece_of(KINDLING, 0, &subs)); } }
        let fuel = |w: &fv_core::world::World| -> i64 { w.cells.iter().map(|c| c.solid[0].0).sum::<i64>() / 1_000 };
        let start = fuel(&w);
        let mut sky = Sky::afternoon();
        if fx { sky.sun_dir[0] = -sky.sun_dir[0] }
        if fy { sky.sun_dir[1] = -sky.sun_dir[1] }
        let mut sim = Sim::new(w, sky);
        if fx { sim.flow.wind_mean[0] = -sim.flow.wind_mean[0] }
        if fy { sim.flow.wind_mean[1] = -sim.flow.wind_mean[1] }
        let mut s = Quiet(Sandbox::from_sim(sim));
        let (lx, ly) = place(corner[0] + light[0], corner[1] + light[1]);
        for i in 0..ticks {
            if i < hold { s.heat(lx as i32, ly as i32, 5, 500); }
            s.step(1);
        }
        s.sim_mut().sync();
        Ok(start - fuel(&s.sim().world))
    };
    Ok((arm(false)?, arm(true)?))
}

/// Mirrored fires must burn the same: 5 %, about four times the largest
/// seed-to-seed difference measured (1.3 % over 20 beds at 120 ticks).
pub const FIRE_TOL_PER_MILLE: i64 = 50;

/// One mirrored fire from a seed (x or y in turn): Err when the two arms
/// burn differently.
pub fn check_mirror_fire(seed: u64) -> Result<(), String> {
    let mut r = Rng::new(seed ^ 0xf12e);
    let c = [r.pick(&[0u16, 0, 4, 9]), r.pick(&[0u16, 4, 9, 9])];
    let l = [r.range(0, 6) as u16, r.range(0, 6) as u16];
    let tw = if seed % 2 == 0 { Twin::Mirror } else { Twin::MirrorY };
    let (a, b) = twin_fire(16, seed as u32 + 1, c, l, 40, 120, tw)?;
    if (a - b).abs() * 1_000 > a.max(b).max(1) * FIRE_TOL_PER_MILLE || a.min(b) <= 0 {
        return Err(format!("mirror fire {tw:?} seed {seed}: bed at {c:?} lit at {l:?} burnt {a} mg, its mirror {b} mg"));
    }
    Ok(())
}

/// How far a strip fire has gone: the furthest cell from the lit end that
/// has lost over half its volatile matter (cells), how many such cells, and
/// all the volatile matter burnt (mg).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spread { pub reach: u16, pub cells: u16, pub mg: i64 }

/// A strip of dry grass (`len` × `wide` cells, `moist` ‰ water) on open
/// ground, lit across one end, with the wind (`wind` mm/s) blowing along
/// it, seen twice ([`Twin`], but not Shift). Samples every `every` ticks.
pub fn twin_strip(seed: u32, len: u16, wide: u16, moist: i64, wind: i64, ticks: u16, every: u16, twin: Twin) -> Result<(Vec<Spread>, Vec<Spread>), String> {
    let along_y = twin == Twin::MirrorY;
    let arm = |second: bool| -> Result<Vec<Spread>, String> {
        let world_seed = if second && twin == Twin::Seed { seed as u64 ^ 0x5eed } else { seed as u64 };
        let (long, short) = ((len as usize + 8).div_ceil(8) * 8, (wide as usize + 8).div_ceil(8) * 8);
        let (nx, ny) = if along_y { (short, long) } else { (long, short) };
        let mut w = fv_wasm::sandbox::flat(nx, ny, 16, world_seed);
        let subs = w.subs.clone();
        let flip = second && twin != Twin::Seed;
        let side = (short - wide as usize) / 2;
        // Cell i along the strip (from its lit end), j across it.
        let at = |i: usize, j: usize| -> (usize, usize) {
            let a = if flip { long - 1 - (4 + i) } else { 4 + i };
            if along_y { (side + j, a) } else { (a, side + j) }
        };
        let dry = Cell::solid_of(GRASS, 1000, moist, Temperature(288_150), &subs);
        let full = dry.solid[0].0;
        for i in 0..len as usize { for j in 0..wide as usize {
            let (x, y) = at(i, j);
            let mut c = dry; c.bonds = w.get(x, y, 4).bonds;
            w.set(x, y, 4, c);
        } }
        let axis = along_y as usize;
        let mut sky = Sky::afternoon();
        if flip { sky.sun_dir[axis] = -sky.sun_dir[axis] }
        let mut sim = Sim::new(w, sky);
        let v = if flip { -wind } else { wind };
        sim.flow.wind_mean = if along_y { [0, v] } else { [v, 0] };
        let mut s = Quiet(Sandbox::from_sim(sim));
        let mut out = vec![];
        for t in 1..=ticks {
            if t <= 20 { for j in 0..wide as usize { let (x, y) = at(0, j); s.heat(x as i32, y as i32, 4, 500); } }
            s.step(1);
            if t % every == 0 {
                s.sim_mut().sync();
                let w = &s.sim().world;
                let mut r = Spread { reach: 0, cells: 0, mg: 0 };
                for i in 0..len as usize { for j in 0..wide as usize {
                    let (x, y) = at(i, j);
                    let c = w.get(x, y, 4);
                    let left = if c.substance == GRASS { c.solid[0].0 } else { 0 };
                    r.mg += (full - left) / 1_000;
                    if left * 2 < full { r.cells += 1; r.reach = r.reach.max(i as u16 + 1) }
                } }
                out.push(r);
            }
        }
        Ok(out)
    };
    Ok((arm(false)?, arm(true)?))
}

/// A mirrored strip fire from a seed: a 3.2 m strip of 6 % grass in a 2 m/s
/// wind for 20 s, in x or y in turn. Err when, from 10 s on, the fronts are
/// over 3 cells apart or the burnt mass differs by over 15 %. (Two seeds of
/// one strip differ by up to 2 cells and 12.8 %; mirrored pairs by up to 2
/// cells and 5.3 %; a quarter of the wind halves the reach.)
pub fn check_mirror_strip(seed: u64) -> Result<(), String> {
    let tw = if seed / 8 % 2 == 0 { Twin::Mirror } else { Twin::MirrorY };
    let (a, b) = twin_strip(seed as u32 + 1, 32, 3, 60, 2_000, 400, 100, tw)?;
    for (k, (a, b)) in a.iter().zip(&b).enumerate().skip(1) {
        if a.reach.abs_diff(b.reach) > 3 || (a.mg - b.mg).abs() * 100 > a.mg.max(b.mg) * 15 || a.reach.min(b.reach) < 2 {
            return Err(format!("mirror strip {tw:?} seed {seed}, tick {}: {a:?}, its mirror {b:?}", (k + 1) * 100));
        }
    }
    Ok(())
}

/// One bit of fuel of any size on open ground, a flame held to it (lead, 25 Dec: every fire until then was of full tufts, so scraps
/// that froze as they burnt went unseen, bug 65).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scrap {
    pub seed: u32, pub substance: u8,
    /// Its solid, of a full cell's; of that, burnt to char and ash; its water,
    /// of its solid. All in thousandths.
    pub size: i64, pub burnt: i64, pub moist: i64,
    /// mm/s along x.
    pub wind: i64,
    /// J a tick held to it for the first `hold` ticks.
    pub joules: i32, pub hold: u32,
    pub night: bool,
}

/// Air can't cool a dry thing below itself; a clear sky takes a few K more.
pub const DRY_BELOW_AIR_K: f64 = 5.0;
/// The same for something that isn't alight: one packet can take 7 to 9 K off
/// a scrap, and it gains that back at 0.3 K a tick (host p8 seed 6336114, p6
/// seed 6102551). Nothing excuses burning fuel for being that cold.
pub const UNLIT_BELOW_AIR_K: f64 = DRY_BELOW_AIR_K + 9.0;
/// Its water drying into bone-dry air at 15 °C takes a wet thing to about
/// 1 °C (the wet bulb), and no lower.
pub const WET_BELOW_AIR_K: f64 = 15.0 + DRY_BELOW_AIR_K;
/// Radiation comes in random packets, so a tiny thing's temperature jumps from
/// tick to tick (58 mg of char: 23 K in one). Those limits are for the mean of
/// this many ticks; in any one tick it may be this much colder still.
pub const MEAN_TICKS: usize = 10;
pub const PACKET_K: f64 = 40.0;

impl Scrap {
    pub fn random(seed: u64) -> Scrap {
        let mut r = Rng::new(seed ^ 0x5c4a);
        // Any size from 1/200 of a full cell up, as many small as large.
        let size = (5.0 * 200f64.powf(r.range(0, 1000) as f64 / 1000.0)) as i64;
        Scrap { seed: seed as u32, substance: r.pick(&[GRASS, GRASS, GRASS, LEAVES, KINDLING, MOSS]), size,
            burnt: r.pick(&[0i64, 0, 200, 600, 900]), moist: r.pick(&[0i64, 100, 300, 900]), wind: r.pick(&[0i64, 700, 1_500, 4_000]),
            joules: r.pick(&[20, 100, 250, 500]), hold: r.pick(&[1, 2, 6, 12, 40]), night: r.chance(300) }
    }

    fn cell(&self, subs: &[Substance]) -> Cell {
        use fv_core::units::Mass;
        let s = &subs[self.substance as usize];
        let t = Temperature(288_150);
        let all = s.full_mass.0 * self.size / 1000;
        // (The burnt part as the ledger's scraps: five of char to one of ash.)
        let dead = all * self.burnt / 1000;
        let live = all - dead;
        let part = |i: usize| live * s.composition[i] / 1000;
        let mut c = Cell::air(t, subs);
        c.substance = self.substance;
        c.solid = [Mass(part(0)), Mass(part(1) + dead * 5 / 6), Mass(live - part(0) - part(1) + dead - dead * 5 / 6)];
        c.water = Mass(all * self.moist / 1000);
        c.set_temperature(t, subs);
        c
    }
}

/// While it burns and after, neither its surface nor its core may be colder
/// than the air by more than its own drying water and the sky explain.
/// `Scrap::seed` keeps only the low 32 bits, so a scrap from a soak seed (far
/// above 2^32) printed "scraps <low bits>", which replays another scrap. Put
/// the whole seed back in the message, so its replay line plays this one.
pub fn full_scrap_seed(e: String, seed: u64) -> String {
    e.replacen(&format!("scraps {}:", seed as u32), &format!("scraps {seed}:"), 1)
}

pub fn check_scrap(p: &Scrap) -> Result<(), String> {
    // (A small box: more threads only get in each other's way.)
    let threads = fv_core::world::THREADS.swap(1, core::sync::atomic::Ordering::Relaxed);
    let r = burn_scrap(p);
    fv_core::world::THREADS.store(threads, core::sync::atomic::Ordering::Relaxed);
    r
}

fn burn_scrap(p: &Scrap) -> Result<(), String> {
    let mut w = fv_wasm::sandbox::flat(8, 8, 16, p.seed as u64);
    let subs = w.subs.clone();
    let (x, y) = (4, 4);
    let z = (0..w.nz).rev().find(|&z| w.get(x, y, z).has_solid() && w.get(x, y, z).substance != GRASS).unwrap() + 1;
    for k in 0..w.nx * w.ny { let (i, j) = (k % w.nx, k / w.nx); if w.get(i, j, z).has_solid() { w.set(i, j, z, Cell::air(w.ambient, &subs)) } }
    w.set(x, y, z, p.cell(&subs));
    let ambient = w.ambient.celsius_f64();
    let mut sim = Sim::new(w, if p.night { Sky::NIGHT } else { Sky::afternoon() });
    sim.flow.wind_mean = [p.wind, 0];
    let mut s = Quiet(Sandbox::from_sim(sim));
    // The last tick it was wet: dew too, and the smoke's own steam.
    let mut wet = None;
    // How much colder than the air it is: surface, core.
    let mut below: Vec<[f64; 2]> = Vec::new();
    let trace = std::env::var_os("FV_SCRAP_TRACE").is_some();
    for i in 0..200 {
        // (A flame for a 10 cm block; a smaller cell gets its share.)
        if i < p.hold { s.heat(x as i32, y as i32, z as i32, p.joules / (crate::K * crate::K * crate::K)); }
        s.step(1);
        let c = *s.sim().world.get(x, y, z);
        if c.substance != p.substance || !c.has_solid() { return Ok(()) }
        if trace { eprintln!("{} surface {:.1} core {:.1} gas {:.1} solid {:?} water {} vapour {} droplets {} front {} lit {}", i + 1, c.surface_temperature(&subs).celsius_f64(), c.solid_temperature(&subs).celsius_f64(), c.gas_temperature().celsius_f64(), c.solid.map(|m| m.0), c.water.0, c.gas[3].0, c.gas[6].0, c.front, c.lit) }
        let air = ambient.min(c.gas_temperature().celsius_f64());
        if c.water.0 > 0 { wet = Some(i) }
        let (surface, core) = (c.surface_temperature(&subs).celsius_f64(), c.solid_temperature(&subs).celsius_f64());
        below.push([air - surface, air - core]);
        let last = &below[below.len().saturating_sub(MEAN_TICKS)..];
        let mean = |k: usize| last.iter().map(|b| b[k]).sum::<f64>() / last.len() as f64;
        let low = |k: usize| {
            // What its water cooled stays cool a while once dry: the wet limit
            // holds as long as it is warming (damp leaves gain 0.08 °C a tick;
            // host p7, seeds 6251634 and 6251654).
            let warming = last.len() == MEAN_TICKS && last[MEAN_TICKS - 1][k] < last[0][k];
            let may = if wet.is_some_and(|w| i <= w + MEAN_TICKS as u32 || warming) { WET_BELOW_AIR_K } else if c.lit { DRY_BELOW_AIR_K } else { UNLIT_BELOW_AIR_K };
            last[last.len() - 1][k] > may + PACKET_K || last.len() == MEAN_TICKS && mean(k) > may
        };
        if low(0) || low(1) {
            // Its mean over these ticks can be too cold when it has warmed
            // again since: say how cold it was, or the cause is lost.
            let coldest = air - last.iter().map(|b| b[0]).fold(f64::MIN, f64::max);
            let was = if surface >= 0.0 && coldest < 0.0 { format!(", was at {coldest:.1} °C") } else { String::new() };
            return Err(format!("scraps {}: {p:?}, tick {}: surface {surface:.1} °C, core {core:.1} °C in air at {air:.1} °C; ({}), solid {:?} µg, water {} µg, front {}, lit: {}{was}", p.seed, i + 1, subs[p.substance as usize].name, c.solid.map(|m| m.0), c.water.0, c.front, c.lit));
        }
    }
    Ok(())
}
