//! Two levels (10 cm and 40 cm) with Berger–Colella refluxing: spike B's
//! test matrix (research/world-scale-2026-11-27, "Spike B") with fv-core's
//! own physics. Rows:
//! 1. refine ↔ coarsen cycles are exact, unbiased, and leave the coarse level unchanged;
//! 2. soot carried through the level edge by moving air: books exact per field; without the register it leaks;
//! 3. heat across the edge in still air: exact, small error against all 10 cm;
//! 4. a grass fire running toward a coarse region: refinement runs ahead, it lights what all-10 cm lights, the coarse level never burns;
//! 5. a hold on a coarse region that a fire approaches is broken (decision 10.2), within spike B's envelope;
//! 6. regrids while a plume moves: exact and deterministic;
//! 7. brick order and thread count give the same bits.
//! Plus: with nothing coarse, the levels change nothing; checkpoints mid-step.
//!
//! `cargo test --release -p fv-core --test levels -- --nocapture` prints the measurements.

use fv_core::cell::{Cell, VOLATILE};
use fv_core::levels::{self, Fields, Order, Params, Remainder, Tags, ENERGY, NF, R};
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::{World, BRICK_CELLS};
use std::time::Instant;

const SOOT: usize = Gas::Soot as usize;

// ───────────────────────────────────────────── scenes and measures

/// A 6.4 × 1.6 × 1.6 m box of air at 15 °C at night, wind `wind` mm/s along +x.
fn air_box(wind: i64) -> Sim {
    let w = World::new(64, 16, 16, 3, celsius(15));
    let mut sim = Sim::new(w, Sky::NIGHT);
    sim.flow.wind_mean = [wind, 0];
    sim
}

/// Bricks whose x (in bricks) is at least `bx0`.
fn from_x(sim: &Sim, bx0: i32) -> Vec<bool> { sim.world.index.keys.iter().map(|k| k[0] >= bx0).collect() }

/// Adds `soot` µg (and `warm` mK of gas temperature) to every cell in the box lo..hi.
fn puff(sim: &mut Sim, lo: [usize; 3], hi: [usize; 3], soot: i64, warm: i64) {
    for z in lo[2]..hi[2] { for y in lo[1]..hi[1] { for x in lo[0]..hi[0] {
        let c = sim.world.get_mut(x, y, z);
        let t = c.gas_temperature();
        c.gas[SOOT] += Mass(soot);
        c.energy = c.gas_capacity() * Temperature(t.0 + warm) + c.latent();
    }}}
    sim.books = fv_core::ledger::Books::open(&sim.world);
}

/// Each coarse cell's gases and gas energy (the coarse level's own where a
/// brick is coarse, else the sum of its 10 cm cells).
fn coarse_sums(sim: &Sim) -> Vec<Fields> {
    let w = &sim.world;
    let nc = [w.nx / R, w.ny / R, w.nz / R];
    let mut out = vec![[0i64; NF]; nc[0] * nc[1] * nc[2]];
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
        let c = ((z / R) * nc[1] + y / R) * nc[0] + x / R;
        let cell = w.get(x, y, z);
        for k in 0..GASES { out[c][k] += cell.gas[k].0 }
        out[c][ENERGY] += cell.energy.0;
    }}}
    if let Some(l) = sim.levels.as_deref() {
        // (The levels number coarse cells brick by brick: `cidx`.)
        for c in 0..out.len() {
            let lc = l.cidx(c % nc[0], c / nc[0] % nc[1], c / (nc[0] * nc[1]));
            if !l.covered(lc) { out[c] = l.coarse[lc]; for f in 0..NF { out[c][f] += l.register[lc][f] } }
        }
    }
    out
}

/// Where the soot is, along x (m): its mass-weighted centre at 40 cm.
fn centre_x(sim: &Sim) -> f64 {
    let cs = coarse_sums(sim);
    let nx = sim.world.nx / R;
    let (mut m, mut mx) = (0f64, 0f64);
    for (c, f) in cs.iter().enumerate() { m += f[SOOT] as f64; mx += f[SOOT] as f64 * ((c % nx) as f64 + 0.5) * 0.4 }
    mx / m
}

fn temp_of(f: &Fields) -> i64 {
    let mut cap = 0i64;
    for k in 0..GASES { cap += (Mass(f[k]) * GAS_SPECIFIC_HEAT[k]).0 }
    let latent = (Mass(f[Gas::Vapour as usize]) * LATENT_HEAT_VAPOUR).0;
    (Energy(f[ENERGY] - latent) / HeatCapacity(cap)).0
}

/// Field error of `a` against the reference `r` at 40 cm: (L1 in ppm of the
/// reference's total, largest cell difference).
fn field_error(a: &Sim, r: &Sim, f: usize) -> (i64, i64) {
    let (ca, cr) = (coarse_sums(a), coarse_sums(r));
    let (mut d, mut s, mut m) = (0i128, 0i128, 0i64);
    for c in 0..ca.len() {
        let e = (ca[c][f] - cr[c][f]).abs();
        d += e as i128; s += cr[c][f].abs() as i128; m = m.max(e);
    }
    (if s == 0 { 0 } else { (d * 1_000_000 / s) as i64 }, m)
}

/// The plume's downwind end, in 40 cm cells: the furthest coarse cell (x)
/// whose soot is at least 0.01 mg per litre of its 64 L (0 if none).
fn plume_end(sim: &Sim) -> usize {
    let nc0 = sim.world.nx / R;
    coarse_sums(sim).iter().enumerate().filter(|(_, f)| f[SOOT] >= 10 * 64).map(|(c, _)| c % nc0 + 1).max().unwrap_or(0)
}

/// Gas temperature error at 40 cm, mK: (max, mean).
fn temp_error(a: &Sim, r: &Sim) -> (i64, i64) {
    let (ca, cr) = (coarse_sums(a), coarse_sums(r));
    let (mut m, mut s) = (0i64, 0i128);
    for c in 0..ca.len() { let e = (temp_of(&ca[c]) - temp_of(&cr[c])).abs(); m = m.max(e); s += e as i128 }
    (m, (s / ca.len() as i128) as i64)
}

/// The books, nothing negative, and (`per_gas`) each gas on its own.
fn check(sim: &Sim, t: u64, per_gas: bool) {
    assert_eq!(sim.energy_gap(), 0, "tick {t}: energy gap");
    assert_eq!(sim.mass_gap(), 0, "tick {t}: mass gap");
    assert_eq!(sim.first_impossible(), None, "tick {t}: a negative store");
    if per_gas {
        let tot = sim.totals();
        // Vapour and droplets as one: mist forms and clears at 10 cm.
        let (v, d) = (Gas::Vapour as usize, Gas::Droplets as usize);
        for k in 0..GASES {
            if k == v || k == d { continue }
            assert_eq!(tot.gas_mass[k], sim.books.start.gas_mass[k] + sim.books.edge_gas[k], "tick {t}: gas {k} isn't exact");
        }
        assert_eq!(tot.gas_mass[v] + tot.gas_mass[d], sim.books.start.gas_mass[v] + sim.books.edge_gas[v] + sim.books.start.gas_mass[d] + sim.books.edge_gas[d], "tick {t}: water isn't exact");
    }
}

/// Fine cell-steps plus coarse cell-steps (all-10 cm: ticks × cells).
fn cell_steps(sim: &Sim, ticks: u64) -> u64 {
    match sim.levels.as_deref() { Some(l) => l.fine_cell_steps + l.coarse_cell_steps, None => ticks * sim.world.cells.len() as u64 }
}

/// Sets each brick to coarse as `want` says (between coarse steps).
fn set_coarse(sim: &mut Sim, want: &[bool]) {
    let w = &mut sim.world;
    sim.levels.as_mut().unwrap().set_coarse(w, want);
}

/// Steps `sim` `ticks` times, checking the books every tick; returns the ms.
fn run(sim: &mut Sim, ticks: u64, per_gas: bool) -> f64 {
    let t0 = Instant::now();
    for t in 0..ticks {
        sim.step();
        check(sim, t + 1, per_gas);
    }
    t0.elapsed().as_secs_f64() * 1e3
}

fn ms(sim: &mut Sim, ticks: u64) -> f64 { let t0 = Instant::now(); for _ in 0..ticks { sim.step() } t0.elapsed().as_secs_f64() * 1e3 }

// ───────────────────────────────────────────── row 1

/// A still field of soot and warmth, noisy at 10 cm.
fn noisy() -> Sim {
    let mut sim = air_box(0);
    for z in 0..16 { for y in 0..16 { for x in 0..64 {
        let h = fv_core::rng::hash(11, x as u64, y as u64, z as u64);
        let c = sim.world.get_mut(x, y, z);
        let t = c.gas_temperature();
        c.gas[SOOT] += Mass((h % 5_000) as i64);
        c.energy = c.gas_capacity() * Temperature(t.0 + (h >> 20) as i64 % 30_000) + c.latent();
    }}}
    sim.books = fv_core::ledger::Books::open(&sim.world);
    sim
}

#[test]
fn row1_refine_and_coarsen_cycles_are_exact_and_leave_the_coarse_level_unchanged() {
    let mut sim = noisy();
    sim.enable_levels(Params { regrid_every: 0, ..Params::default() }, &vec![false; 32]);
    let coarse0 = coarse_sums(&sim);
    let (half, shifted, none) = (from_x(&sim, 4), from_x(&sim, 3), vec![false; 32]);
    let mut after_first = 0;
    for cycle in 1..=100 {
        for want in [&half, &none, &shifted, &none] {
            set_coarse(&mut sim, want);
            check(&sim, cycle, true);
            assert!(coarse_sums(&sim) == coarse0, "cycle {cycle}: the coarse level changed");
        }
        if cycle == 1 { after_first = sim.world.hash() }
    }
    assert_eq!(sim.world.hash(), after_first, "prolong ∘ restrict is a fixed point after the first cycle");
    // What the first coarsening loses: the 10 cm detail (A4), not drift.
    let fresh = noisy();
    let worst = (0..sim.world.cells.len()).map(|i| (sim.world.cells[i].gas_temperature().0 - fresh.world.cells[i].gas_temperature().0).abs()).max().unwrap();
    eprintln!("row 1: 100 cycles × 4 regrids exact; coarse level unchanged; fixed point after cycle 1; 10 cm detail lost on first coarsening up to {:.1} K", worst as f64 / 1e3);
}

#[test]
fn row1_the_fair_remainder_is_unbiased() {
    // Flat parents: only the remainder places anything off-centre.
    let trials = 200_000u64;
    let moment = |mode: Remainder| {
        let mut m = [0i128; 3];
        for t in 0..trials {
            let p = 64 * 1_000 + (fv_core::rng::hash(5, t, 0, 0) % 64) as i64;
            let gc = [(t % 97) as usize * 4, (t / 97 % 89) as usize * 4, (t / 8633) as usize * 4];
            let kids = levels::prolong(p, [(None, None); 3], gc, (t % 8) as usize, mode);
            assert_eq!(kids.iter().sum::<i64>(), p);
            for k in 0..64 { let o = [(k % 4) as i128 * 2 - 3, (k / 4 % 4) as i128 * 2 - 3, (k / 16) as i128 * 2 - 3]; for a in 0..3 { m[a] += (kids[k] - 1_000) as i128 * o[a] } }
        }
        m.map(|v| v as f64 / 2.0 / trials as f64)
    };
    let (fair, index) = (moment(Remainder::Fair), moment(Remainder::IndexOrder));
    eprintln!("row 1: remainder moment (x, y, z) per parent: fair {fair:.3?}, index order {index:.3?}");
    for a in 0..3 { assert!(fair[a].abs() < 0.2, "the fair remainder is unbiased: {fair:?}") }
    assert!(index[2] < -10.0, "index order pushes remainders toward −z: {index:?}");
}

// ───────────────────────────────────────────── row 2

/// A puff of soot 0.8 m across, from 0.2 m into the box, 2.2 m upwind of
/// the level edge (row 2 puts it at x = 3.2 m). (From 0.8 m until issue
/// #36: with the box's wind as set, the puff reached the edge sooner.)
fn soot_scene(wind: i64) -> Sim { let mut s = air_box(wind); puff(&mut s, [2, 4, 4], [10, 12, 12], 2_000, 0); s }

#[test]
fn row2_soot_carried_through_the_edge_keeps_every_field_exact_and_leaks_without_the_register() {
    let ticks = 200;
    let mut fine = soot_scene(1_000);
    let fine_ms = ms(&mut fine, ticks);
    let mut amr = soot_scene(1_000);
    let patch = from_x(&amr, 4);
    amr.enable_levels(Params { regrid_every: 0, ..Params::default() }, &patch);
    let amr_ms = run(&mut amr, ticks, true);
    let (l1, max) = field_error(&amr, &fine, SOOT);
    let (tmax, tmean) = temp_error(&amr, &fine);
    // Over time, against all-10 cm, with the whole box at 40 cm for scale.
    {
        let (mut f, mut a, mut c) = (soot_scene(1_000), soot_scene(1_000), soot_scene(1_000));
        a.enable_levels(Params { regrid_every: 0, ..Params::default() }, &patch);
        c.enable_levels(Params { regrid_every: 0, ..Params::default() }, &vec![true; 32]);
        for t in 1..=ticks {
            f.step(); a.step(); c.step();
            if t % 20 == 0 {
                let left = f.totals().gas_mass[SOOT] as f64 / f.books.start.gas_mass[SOOT] as f64;
                let (ea, ec) = (field_error(&a, &f, SOOT).0, field_error(&c, &f, SOOT).0);
                eprintln!("row 2, {:.0} s ({:.0} % of the soot still in the box): soot L1 AMR {:.1} %, all 40 cm {:.1} %; soot centre x: all 10 cm {:.2} m, AMR {:.2} m, all 40 cm {:.2} m",
                    t as f64 / 20.0, left * 100.0, ea as f64 / 1e4, ec as f64 / 1e4, centre_x(&f), centre_x(&a), centre_x(&c));
                // Absolute bounds against all 10 cm (the lead's ruling, 7 Dec:
                // once every coarse face shares its push, all-40 cm got much
                // closer too, so a ratio to it no longer measures AMR). They
                // are checked where the puff has travelled as far as it had
                // at 5 s and 8 s before issue #36, when the box's wind sagged
                // inside it to a third (puff 0.33 m/s; now 0.62 m/s): at 3 s
                // and 5 s. At equal travel (the puff's centre near 4 m), main
                // gave 30.7 % and #36 20.7 %.
                if t == 60 { assert!(ea <= 160_000, "AMR's soot error at 3 s: {} %", ea as f64 / 1e4) }
                if t == 100 { assert!(ea <= 400_000, "AMR's soot error at 5 s: {} %", ea as f64 / 1e4) }
            }
        }
    }
    // Without the register.
    let mut leaky = soot_scene(1_000);
    leaky.enable_levels(Params { regrid_every: 0, reflux: false, ..Params::default() }, &patch);
    let mut worst = (0i128, 0i128);
    for _ in 0..ticks {
        leaky.step();
        let tot = leaky.totals();
        let soot = tot.gas_mass[SOOT] - leaky.books.start.gas_mass[SOOT] - leaky.books.edge_gas[SOOT];
        if soot.abs() > worst.0.abs() { worst.0 = soot }
        if leaky.energy_gap().abs() > worst.1.abs() { worst.1 = leaky.energy_gap() }
    }
    let total_soot = fine.books.start.gas_mass[SOOT];
    let cs = cell_steps(&amr, ticks) as f64 / cell_steps(&fine, ticks) as f64;
    eprintln!("row 2: books exact per gas every tick; soot L1 {:.2} % (max {max} µg per 40 cm cell), temp err max {:.2} K mean {:.3} K; without the register soot gap {:.3} g of {:.3} g, energy gap {} J; cost {cs:.2}× cell-steps, {amr_ms:.0} ms vs {fine_ms:.0} ms all-10 cm",
        l1 as f64 / 1e4, tmax as f64 / 1e3, tmean as f64 / 1e3, worst.0 as f64 / 1e6, total_soot as f64 / 1e6, worst.1 / 1_000_000);
    assert!(worst.0 != 0 && worst.1 != 0, "without the register the edge leaks");
    assert!(l1 < 600_000, "soot within 60 % L1 at 40 cm after 10 s: {l1} ppm");
}

// ───────────────────────────────────────────── row 3

#[test]
fn row3_heat_across_the_edge_in_still_air_is_exact_and_close_to_all_fine() {
    let ticks = 200;
    let warm = |s: &mut Sim| puff(s, [24, 0, 0], [32, 16, 16], 0, 20_000);
    let mut fine = air_box(0); warm(&mut fine);
    let fine_ms = ms(&mut fine, ticks);
    let mut amr = air_box(0); warm(&mut amr);
    let patch = from_x(&amr, 4);
    amr.enable_levels(Params { regrid_every: 0, ..Params::default() }, &patch);
    let amr_ms = run(&mut amr, ticks, true);
    let (tmax, tmean) = temp_error(&amr, &fine);
    let mut leaky = air_box(0); warm(&mut leaky);
    leaky.enable_levels(Params { regrid_every: 0, reflux: false, ..Params::default() }, &patch);
    for _ in 0..ticks { leaky.step() }
    eprintln!("row 3: books exact; temp err at 40 cm max {:.2} K mean {:.3} K; without the register an energy gap of {} J; {amr_ms:.0} ms vs {fine_ms:.0} ms",
        tmax as f64 / 1e3, tmean as f64 / 1e3, leaky.energy_gap() / 1_000_000);
    assert!(leaky.energy_gap() != 0);
    assert!(tmax < 5_000 && tmean < 500, "heat across the edge close to all 10 cm: {tmax} / {tmean} mK");
}

// ───────────────────────────────────────────── rows 6 and 7

/// A warm, sooty puff carried by a 0.7 m/s wind, the levels following it.
fn plume(order: Order) -> Sim { plume_with(order, false) }

fn plume_with(order: Order, sparse: bool) -> Sim {
    let mut s = air_box(700);
    puff(&mut s, [4, 4, 2], [12, 12, 10], 3_000, 15_000);
    // The puff is faint (3 mg of soot a litre, +15 K): tags to match.
    s.enable_levels(Params { order, sparse, tags: Tags { t_spread: 2_000, soot_spread: 200, ..Tags::default() }, ..Params::default() }, &vec![false; 32]);
    s
}

/// Rows 6 and 7 on the sparse pool: a plume moving through regrids keeps
/// every gas exact every tick, the pool and its window follow it, and the
/// bits don't depend on brick order or threads.
#[test]
fn rows6_and_7_on_the_sparse_pool() {
    let ticks = 200;
    let hashes = |order: Order, threads: usize| -> (Vec<u64>, usize, usize) {
        fv_core::world::THREADS.store(threads, core::sync::atomic::Ordering::Relaxed);
        let mut s = plume_with(order, true);
        let (mut least, mut most) = (usize::MAX, 0);
        let h = (1..=ticks).map(|t| {
            s.step();
            check(&s, t, true);
            least = least.min(s.world.bricks());
            most = most.max(s.world.bricks());
            s.hash()
        }).collect();
        fv_core::world::THREADS.store(0, core::sync::atomic::Ordering::Relaxed);
        (h, least, most)
    };
    let (base, least, most) = hashes(Order::Canonical, 0);
    assert!(least < 32 && most > least, "the pool follows the plume: {least}…{most} of 32 bricks resident");
    for (order, threads) in [(Order::Canonical, 0), (Order::Reverse, 0), (Order::Shuffled(7), 1)] {
        assert_eq!(hashes(order, threads).0, base, "{order:?} on {threads} threads differs");
    }
    eprintln!("rows 6 and 7, sparse pool: every gas exact every tick; {least}…{most} of 32 bricks resident; same bits twice, in reverse and shuffled order, on 1 and 4 threads");
}

#[test]
fn row6_regrids_while_a_plume_moves_are_exact_and_deterministic() {
    let ticks = 200;
    let mut fine = air_box(700);
    puff(&mut fine, [4, 4, 2], [12, 12, 10], 3_000, 15_000);
    let fine_ms = ms(&mut fine, ticks);
    let (mut a, mut b) = (plume(Order::Canonical), plume(Order::Canonical));
    let t0 = Instant::now();
    let mut coarse_seen = 0;
    for t in 1..=ticks {
        a.step();
        b.step();
        check(&a, t, true);
        assert_eq!(a.hash(), b.hash(), "tick {t}: the same run twice differs");
        coarse_seen = coarse_seen.max(a.levels.as_ref().unwrap().coarse_bricks());
    }
    let amr_ms = t0.elapsed().as_secs_f64() * 1e3 / 2.0;
    let (l1, _) = field_error(&a, &fine, SOOT);
    let (tmax, tmean) = temp_error(&a, &fine);
    let lv = a.levels.as_ref().unwrap();
    let cs = cell_steps(&a, ticks) as f64 / cell_steps(&fine, ticks) as f64;
    eprintln!("row 6: {} regrids changed the levels (up to {coarse_seen} of 32 bricks coarse); books exact; same run twice identical; soot L1 {:.2} %, temp err max {:.2} K mean {:.3} K; cost {cs:.2}× cell-steps, {amr_ms:.0} ms vs {fine_ms:.0} ms",
        lv.regrids_changed, l1 as f64 / 1e4, tmax as f64 / 1e3, tmean as f64 / 1e3);
    assert!(lv.regrids_changed > 2 && coarse_seen > 0, "the levels follow the plume");
}

#[test]
fn row7_brick_order_and_threads_give_the_same_bits() {
    let ticks = 120;
    let hashes = |order: Order, threads: usize| -> Vec<u64> {
        fv_core::world::THREADS.store(threads, core::sync::atomic::Ordering::Relaxed);
        let mut s = plume(order);
        let h = (0..ticks).map(|_| { s.step(); s.hash() }).collect();
        fv_core::world::THREADS.store(0, core::sync::atomic::Ordering::Relaxed);
        h
    };
    let base = hashes(Order::Canonical, 0);
    for (order, threads) in [(Order::Reverse, 0), (Order::Shuffled(7), 0), (Order::Canonical, 1), (Order::Shuffled(99), 1)] {
        assert_eq!(hashes(order, threads), base, "{order:?} on {threads} threads differs");
    }
    eprintln!("row 7: canonical, reverse and shuffled brick orders × 1 and 4 threads: every tick's hash identical over {ticks} ticks");
}

// ───────────────────────────────────────────── rows 4 and 5: a grass fire

const FIRE_W: usize = 64;

/// Dry grass over the whole floor of the box, lit along x = 2..4 for 5 s,
/// with a 1 m/s wind along +x.
fn grass_fire() -> Sim { grass_fire_in(1_000) }

fn grass_fire_in(wind: i64) -> Sim {
    let mut sim = air_box(wind);
    let subs = sim.world.subs.clone();
    let grass = Cell::solid_of(GRASS, 1000, 100, celsius(15), &subs);
    for y in 0..16 { for x in 0..FIRE_W { sim.world.set(x, y, 0, grass) } }
    sim.books = fv_core::ledger::Books::open(&sim.world);
    let mut seq = 0;
    for t in 0..100 { for y in 0..16 { for x in 2..4 {
        seq += 1;
        sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: 0, energy: joules(400) } });
    }}}
    sim
}

/// The first tick each grass cell had lost a tenth of its fuel (u64::MAX: never).
struct Burn { at: Vec<u64>, full: i64 }
impl Burn {
    fn new(sim: &Sim) -> Burn { Burn { at: vec![u64::MAX; FIRE_W * 16], full: sim.world.get(10, 8, 0).solid[VOLATILE].0 } }
    fn note(&mut self, sim: &Sim, t: u64) {
        for y in 0..16 { for x in 0..FIRE_W {
            let k = y * FIRE_W + x;
            if self.at[k] == u64::MAX && sim.world.get(x, y, 0).solid[VOLATILE].0 < self.full * 9 / 10 { self.at[k] = t }
        }}
    }
    fn front(&self) -> usize { (0..FIRE_W).filter(|&x| (0..16).any(|y| self.at[y * FIRE_W + x] != u64::MAX)).max().unwrap_or(0) }
    fn lit(&self) -> usize { self.at.iter().filter(|&&t| t != u64::MAX).count() }
}

/// No cell of a coarse brick burns (the coarse level has no reaction).
fn coarse_never_burns(sim: &Sim, t: u64) {
    let l = sim.levels.as_ref().unwrap();
    for b in 0..sim.world.bricks() {
        if !l.is_coarse[l.gidx(sim.world.index.keys[b])] { continue }
        assert!(sim.world.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS].iter().all(|c| !c.lit && c.flame.0 == 0), "tick {t}: a coarse brick burns");
    }
}

const FIRE_TICKS: u64 = 1_600;

fn fine_fire() -> (Burn, Sim, f64) {
    let mut fine = grass_fire();
    let mut burn = Burn::new(&fine);
    let t0 = Instant::now();
    for t in 1..=FIRE_TICKS {
        fine.step();
        burn.note(&fine, t);
        if t % 200 == 0 { eprintln!("all 10 cm, t {:.0} s: front at x = {}, {} grass cells burnt", t as f64 / 20.0, burn.front(), burn.lit()) }
    }
    (burn, fine, t0.elapsed().as_secs_f64() * 1e3)
}

/// Delays (ticks) of the AMR run's burning against the reference's, over
/// the cells the reference burns: (missed, mean, min, max).
fn delays(a: &Burn, r: &Burn) -> (usize, f64, i64, i64) {
    let (mut missed, mut sum, mut n, mut lo, mut hi) = (0, 0i64, 0i64, i64::MAX, i64::MIN);
    for k in 0..r.at.len() {
        if r.at[k] == u64::MAX { continue }
        if a.at[k] == u64::MAX { missed += 1; continue }
        let d = a.at[k] as i64 - r.at[k] as i64;
        sum += d; n += 1; lo = lo.min(d); hi = hi.max(d);
    }
    (missed, sum as f64 / n.max(1) as f64, lo, hi)
}

#[test]
fn rows4_and_5_a_grass_fire_refines_ahead_of_itself_and_the_coarse_level_never_burns() {
    let (rb, fine, fine_ms) = fine_fire();
    for (name, tags) in [("default tags", Tags::default())] {
    // Row 4: everything beyond the first 1.6 m starts coarse; the tags follow the fire.
    let mut amr = grass_fire();
    let start = from_x(&amr, 2);
    amr.enable_levels(Params { tags, ..Params::default() }, &start);
    let mut ab = Burn::new(&amr);
    let t0 = Instant::now();
    let mut most_coarse = 0;
    for t in 1..=FIRE_TICKS {
        amr.step();
        check(&amr, t, false);
        coarse_never_burns(&amr, t);
        never_coarse_near_fire(&amr, t);
        ab.note(&amr, t);
        let lv = amr.levels.as_ref().unwrap();
        most_coarse = most_coarse.max(lv.coarse_bricks());
        if t % 100 == 0 { eprintln!("row 4, {name}, t {:.0} s: front at x = {}, {} burnt, {} of 32 bricks coarse", t as f64 / 20.0, ab.front(), ab.lit(), lv.coarse_bricks()) }
    }
    let amr_ms = t0.elapsed().as_secs_f64() * 1e3;
    let (missed, mean, lo, hi) = delays(&ab, &rb);
    let (l1, _) = field_error(&amr, &fine, SOOT);
    let (tmax, tmean) = temp_error(&amr, &fine);
    let cs = cell_steps(&amr, FIRE_TICKS) as f64 / cell_steps(&fine, FIRE_TICKS) as f64;
    eprintln!("row 4, {name}: all 10 cm burns {} cells; AMR {} (missed {missed}), delay mean {mean:.1} ticks (range {lo}…{hi}); soot L1 {:.1} %, temp err max {:.0} K mean {:.2} K; up to {most_coarse} bricks coarse; cost {cs:.2}× cell-steps, {amr_ms:.0} ms vs {fine_ms:.0} ms",
        rb.lit(), ab.lit(), l1 as f64 / 1e4, tmax as f64 / 1e3, tmean as f64 / 1e3);
    assert_eq!(missed, 0, "every cell the all-10 cm fire burns, the AMR fire burns");
    }

    // Row 5: trying to hold the far half coarse (no regrid at all) while the
    // front arrives. Decision 10.2 forbids it in the near field: every coarse
    // step's end refines whatever lies within a fire's reach, so the hold is
    // broken as the fire comes, and the burn meets spike B's own envelope
    // (mean delay within 2 coarse steps, each within 12). A region left
    // coarse while a fire arrives exists only as 10.4's far-field fire (stage 5b).
    let hold = 4;
    let mut held = grass_fire();
    held.enable_levels(Params { regrid_every: 0, ..Params::default() }, &from_x(&held, hold));
    let mut hb = Burn::new(&held);
    for t in 1..=FIRE_TICKS {
        held.step();
        check(&held, t, false);
        coarse_never_burns(&held, t);
        never_coarse_near_fire(&held, t);
        hb.note(&held, t);
    }
    let (missed5, mean5, lo5, hi5) = delays(&hb, &rb);
    eprintln!("row 5: a hold the fire breaks: burnt {} of {} (missed {missed5}), delay mean {mean5:.1} ticks (range {lo5}…{hi5})", hb.lit(), rb.lit());
    assert_eq!(missed5, 0, "everything the all-10 cm fire burns, burns");
    assert!(mean5.abs() <= 8.0 && lo5 >= -48 && hi5 <= 48, "spike B's envelope: delays {mean5} ({lo5}…{hi5}) ticks");
}

/// At every coarse step's end, no coarse brick lies within a fire's reach.
fn never_coarse_near_fire(sim: &Sim, t: u64) {
    let l = sim.levels.as_ref().unwrap();
    if l.sub != 0 { return }
    let near = l.near_fire(&sim.world);
    for b in 0..l.box_bricks() { assert!(!(near[b] && l.is_coarse[b]), "tick {t}: brick {b} is coarse within a fire's reach") }
}

/// The all-10 cm fire at tick `t` (re-run; the fire is deterministic).
fn fine_at(t: u64) -> Sim { let mut s = grass_fire(); for _ in 0..t { s.step() } s }

// ───────────────────────────────────────────── nothing coarse, checkpoints

#[test]
fn with_nothing_coarse_the_levels_change_nothing() {
    let make = || {
        let v = fv_core::scene::valley(5, 32, 32, 60);
        let (cx, cy) = (v.crib.0.min(28), v.crib.1.min(28));
        let gz = v.ground_at(cx, cy) as u16 + 1;
        let mut sim = Sim::new(v.world, Sky::afternoon());
        for t in 0..40 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: cx as u16, y: cy as u16, z: gz, energy: joules(250) } }) }
        sim
    };
    let (mut plain, mut lv) = (make(), make());
    lv.enable_levels(Params { regrid_every: 0, ..Params::default() }, &vec![false; lv.world.bricks()]);
    for t in 1..=80 {
        plain.step();
        lv.step();
        assert_eq!(plain.world.hash(), lv.world.hash(), "tick {t}: the world differs");
        assert_eq!(plain.hash(), lv.hash(), "tick {t}: the state differs");
        assert_eq!(plain.books, lv.books, "tick {t}: the books differ");
        assert_eq!(lv.energy_gap(), 0);
    }
}

#[test]
fn a_checkpoint_mid_coarse_step_carries_on_identically() {
    let mut a = plume(Order::Canonical);
    for _ in 0..42 { a.step() } // into a coarse step, with bricks coarse
    assert!(a.levels.as_ref().unwrap().sub != 0 && a.levels.as_ref().unwrap().any_coarse());
    let mut b = fv_core::checkpoint::import(&fv_core::checkpoint::export(&a));
    assert_eq!(a.hash(), b.hash());
    for t in 1..=60 {
        a.step();
        b.step();
        assert_eq!(a.hash(), b.hash(), "tick {t} after the checkpoint");
        check(&b, t, true);
    }
}

#[test]
fn smoke_soot_through_the_edge() {
    let mut fine = air_box(1_000);
    puff(&mut fine, [8, 4, 4], [16, 12, 12], 2_000, 0);
    let mut amr = air_box(1_000);
    puff(&mut amr, [8, 4, 4], [16, 12, 12], 2_000, 0);
    let coarse = from_x(&amr, 4);
    amr.enable_levels(Params { regrid_every: 0, ..Params::default() }, &coarse);
    check(&amr, 0, true);
    for t in 1..=80u64 {
        fine.step();
        amr.step();
        check(&amr, t, true);
        if t % 20 == 0 {
            let (l1, max) = field_error(&amr, &fine, SOOT);
            eprintln!("t {t}: soot L1 {:.2} % max {max}; temp err {:?}", l1 as f64 / 1e4, temp_error(&amr, &fine));
        }
    }
}

// ───────────────────────────────────────────── row 4 at scale

/// A long box for row 4: `nx` × 16 × `nz` cells of 10 cm, dry grass along
/// the whole floor, lit along x = 2..4 for 5 s, wind `wind` mm/s along +x;
/// bricks at x ≥ `coarse_from` (in bricks) start coarse.
#[derive(Clone, Copy, Debug)]
struct Strip { nx: usize, nz: usize, wind: i64, ticks: u64, coarse_from: i32 }

impl Strip {
    const NY: usize = 16;

    fn sim(&self) -> Sim {
        let w = World::new(self.nx, Self::NY, self.nz, 3, celsius(15));
        let mut sim = Sim::new(w, Sky::NIGHT);
        sim.flow.wind_mean = [self.wind, 0];
        let subs = sim.world.subs.clone();
        let grass = Cell::solid_of(GRASS, 1000, 100, celsius(15), &subs);
        for y in 0..Self::NY { for x in 0..self.nx { sim.world.set(x, y, 0, grass) } }
        sim.books = fv_core::ledger::Books::open(&sim.world);
        let mut seq = 0;
        for t in 0..100 { for y in 0..Self::NY { for x in 2..4 {
            seq += 1;
            sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: 0, energy: joules(400) } });
        }}}
        sim
    }

    fn bricks(&self) -> usize { self.nx / 8 * (Self::NY / 8) * self.nz.div_ceil(8) }
}

/// The first tick each grass cell of a strip had lost a tenth of its fuel.
struct StripBurn { nx: usize, at: Vec<u64>, full: i64 }
impl StripBurn {
    fn new(sim: &Sim) -> StripBurn { StripBurn { nx: sim.world.nx, at: vec![u64::MAX; sim.world.nx * Strip::NY], full: sim.world.get(10, 8, 0).solid[VOLATILE].0 } }
    fn note(&mut self, sim: &Sim, t: u64) {
        for y in 0..Strip::NY { for x in 0..self.nx {
            let k = y * self.nx + x;
            if self.at[k] == u64::MAX && sim.world.get(x, y, 0).solid[VOLATILE].0 < self.full * 9 / 10 { self.at[k] = t }
        }}
    }
    /// The furthest x with a burnt cell.
    fn front(&self) -> usize { (0..self.nx).filter(|&x| (0..Strip::NY).any(|y| self.at[y * self.nx + x] != u64::MAX)).max().unwrap_or(0) }
    fn lit(&self) -> usize { self.at.iter().filter(|&&t| t != u64::MAX).count() }
    /// Delays (ticks) of `self` against the reference `r` over the cells `r`
    /// burns: (missed, mean, min, max).
    fn delays(&self, r: &StripBurn) -> (usize, f64, i64, i64) {
        let (mut missed, mut sum, mut n, mut lo, mut hi) = (0, 0i64, 0i64, i64::MAX, i64::MIN);
        for k in 0..r.at.len() {
            if r.at[k] == u64::MAX { continue }
            if self.at[k] == u64::MAX { missed += 1; continue }
            let d = self.at[k] as i64 - r.at[k] as i64;
            sum += d; n += 1; lo = lo.min(d); hi = hi.max(d);
        }
        (missed, sum as f64 / n.max(1) as f64, lo, hi)
    }
}

/// The furthest brick column (x, in bricks) that is coarse anywhere, and the
/// nearest: where the coarse region starts.
fn coarse_starts_at(sim: &Sim) -> Option<i32> {
    let l = sim.levels.as_ref().unwrap();
    (0..l.box_bricks()).filter(|&b| l.is_coarse[b]).map(|b| l.gkey(b)[0]).min()
}

/// Runs the strip all at 10 cm and with levels side by side, and asserts
/// row 4 at scale: the books exact every tick; the coarse level never burns;
/// no coarse brick within a fire's reach at any coarse step's end; every
/// cell the all-10 cm fire burns, burns, within spike B's envelope (delay =
/// AMR tick − all-10 cm tick: mean within ±2 coarse steps = 8 ticks, each
/// within ±12 = 48 ticks, as row 5; a cell the all-10 cm fire burns near
/// its end may burn after it, within that envelope); and a real coarse
/// share all along (`min_share`: the least share of bricks coarse at any
/// coarse step's end).
fn strip_row4(s: Strip, name: &str, min_share: f64) { strip_row4_with(s, name, min_share, false) }

/// The long strips' bar: the least coarse share falls to nothing once the
/// fire and its plume fill the strip (as all 10 cm runs show them: they
/// reach its far end by 25 s), so the coarse share is held on average.
const LONG_MEAN_SHARE: f64 = 0.2;

/// [`strip_row4`], with the levels on the sparse pool or not.
fn strip_row4_with(s: Strip, name: &str, min_share: f64, sparse: bool) {
    let ring = std::env::var("RING").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let mut fine = s.sim();
    let mut amr = s.sim();
    let nb = s.bricks();
    let start: Vec<bool> = amr.world.index.keys.iter().map(|k| k[0] >= s.coarse_from).collect();
    amr.enable_levels(Params { sparse, ring, ..Params::default() }, &start);
    let (mut fb, mut ab) = (StripBurn::new(&fine), StripBurn::new(&amr));
    let (mut fine_ms, mut amr_ms) = (0f64, 0f64);
    let (mut coarse_sum, mut coarse_min, mut coarse_steps) = (0u64, usize::MAX, 0u64);
    let mut errs = Vec::new();
    let mut timeline = Vec::new();
    for t in 1..=s.ticks {
        let t0 = Instant::now();
        fine.step();
        fine_ms += t0.elapsed().as_secs_f64() * 1e3;
        let t0 = Instant::now();
        amr.step();
        amr_ms += t0.elapsed().as_secs_f64() * 1e3;
        check(&amr, t, false);
        coarse_never_burns(&amr, t);
        never_coarse_near_fire(&amr, t);
        fb.note(&fine, t);
        ab.note(&amr, t);
        let lv = amr.levels.as_ref().unwrap();
        if lv.sub == 0 {
            let n = lv.coarse_bricks();
            coarse_sum += n as u64; coarse_min = coarse_min.min(n); coarse_steps += 1;
        }
        if t % 40 == 0 {
            let fire = lv.fire_bricks(&amr.world);
            let fire_x = (0..amr.world.bricks()).filter(|&b| fire[b]).map(|b| amr.world.index.keys[b][0]).max();
            timeline.push((t, fb.front(), ab.front(), fire_x, lv.coarse_bricks(), coarse_starts_at(&amr)));
        }
        if t % 100 == 0 {
            let (l1, _) = field_error(&amr, &fine, SOOT);
            let (tmax, tmean) = temp_error(&amr, &fine);
            errs.push((t, l1, tmax, tmean, plume_end(&amr), plume_end(&fine)));
        }
    }
    let cs_a = cell_steps(&amr, s.ticks);
    let cs_f = cell_steps(&fine, s.ticks);
    // A cell the reference burns in its last ticks may burn in the AMR run
    // just after the reference stops: a delay inside the envelope, not a
    // miss. So the AMR run alone goes on, with the same checks each tick,
    // while any cell the reference burnt is still unburnt in it, for at
    // most the envelope's 48 ticks. (With the over term at six ticks, cell
    // (19, 11) of the sparse pool's strip crossed the 90 % mark in the
    // reference at its last tick, 240, at 3,417,138 of a 3,420,000 mark,
    // and in the AMR run at 3,420,557 then: about 0.12 of a tick behind,
    // burning at the same rate, it crossed at 241.) No check here counts
    // cells the AMR run burns that the reference doesn't, so the
    // reference isn't stepped on in turn.
    let behind = |ab: &StripBurn| (0..fb.at.len()).any(|k| fb.at[k] != u64::MAX && ab.at[k] == u64::MAX);
    let amr_lit = ab.lit();
    let mut t = s.ticks;
    while behind(&ab) && t < s.ticks + 48 {
        t += 1;
        amr.step();
        check(&amr, t, false);
        coarse_never_burns(&amr, t);
        never_coarse_near_fire(&amr, t);
        ab.note(&amr, t);
    }
    let (missed, mean, lo, hi) = ab.delays(&fb);
    let coarse_mean = coarse_sum as f64 / coarse_steps as f64;
    eprintln!("{name}: {} × 1.6 × {} m, {nb} bricks, wind {} m/s, {} s, coarse from brick x = {} at the start", s.nx as f64 / 10.0, s.nz as f64 / 10.0, s.wind as f64 / 1e3, s.ticks / 20, s.coarse_from);
    for (t, ff, af, fx, n, from) in &timeline {
        eprintln!("{name}, t {:>2} s: ground front x = {ff} (10 cm) / {af} (AMR) cells; fire up to brick x = {fx:?}; coarse {n:>3} of {nb} ({:>2.0} %), from brick x = {from:?}", t / 20, *n as f64 / nb as f64 * 100.0);
    }
    for (t, l1, tmax, tmean, pa, pf) in &errs { eprintln!("{name}, t {:>2} s: soot L1 {:.1} %, gas temperature error at 40 cm max {:.1} K mean {:.2} K, plume to {:.1} m (all 10 cm {:.1} m)", t / 20, *l1 as f64 / 1e4, *tmax as f64 / 1e3, *tmean as f64 / 1e3, *pa as f64 * 0.4, *pf as f64 * 0.4) }
    eprintln!("{name}: all 10 cm burns {} grass cells (front x = {}), AMR {amr_lit} (missed {missed}, AMR on {} ticks after); delay mean {mean:.2} ticks (range {lo}…{hi}); coarse share mean {:.0} %, least {:.0} % ({coarse_min} of {nb}); cost {:.3}× cell-steps ({cs_a} vs {cs_f}), {amr_ms:.0} ms vs {fine_ms:.0} ms all-10 cm",
        fb.lit(), fb.front(), t - s.ticks, coarse_mean / nb as f64 * 100.0, coarse_min as f64 / nb as f64 * 100.0, cs_a as f64 / cs_f as f64);
    assert!(fb.lit() >= Strip::NY * 16, "the reference fire runs well along the strip: {} cells", fb.lit());
    assert_eq!(missed, 0, "every cell the all-10 cm fire burns, the AMR fire burns");
    assert!(mean.abs() <= 8.0 && lo >= -48 && hi <= 48, "spike B's envelope: delays {mean} ({lo}…{hi}) ticks");
    assert!(coarse_min as f64 >= min_share * nb as f64, "a coarse share all along: least {coarse_min} of {nb} bricks");
    if min_share == 0.0 && s.ticks >= 1_000 { assert!(coarse_mean >= LONG_MEAN_SHARE * nb as f64, "a coarse share on average: {:.0} %", coarse_mean / nb as f64 * 100.0) }
    // What the levels may cost the smoke, as it looks: soot at 40 cm within
    // 6 % (L1) of the all-10 cm run's, and the plume's downwind end within
    // 8 % of its (to 0.01 mg/L soot).
    for (t, l1, _, _, pa, pf) in &errs {
        assert!(*l1 <= 60_000, "{name}, t {} s: soot L1 {:.1} % (at most 6 %)", t / 20, *l1 as f64 / 1e4);
        assert!((*pa as i64 - *pf as i64).abs() * 100 <= 8 * *pf as i64, "{name}, t {} s: plume to {:.1} m, all 10 cm {:.1} m (within 8 %)", t / 20, *pa as f64 * 0.4, *pf as f64 * 0.4);
    }
    // Refinement ran ahead: the coarse region retreated before the fire (as
    // far as it went: on the long strips none is left once the plume
    // fills it).
    let (from0, from1) = (timeline[0].5.unwrap(), timeline.iter().filter_map(|t| t.5).max().unwrap());
    assert!(from1 >= from0 + 4, "refinement runs ahead of the fire: coarse from brick {from0} to {from1}");
    assert!(cs_a < cs_f, "the levels save cell-steps");
}

/// Row 4 at scale: a 25.6 m strip, 1.6 m wide and high, the fire's first
/// 12 s. In the 6.4 m box the fire's reach (3 bricks) plus the flames aloft
/// 2–3 bricks ahead of the ground front cover the whole box within 5 s; here
/// the far 8 m and more stay coarse throughout. Headroom doesn't help: at
/// 2.4 m the plume's flames run further ahead. (It was a 12.8 m strip for
/// 20 s until issue #36: with the box's wind as set at its sides, rather
/// than sagging to a third inside it, the fire runs faster and the warm,
/// sooty air ahead of it refined the whole 12.8 m within 10 s.)
///
/// (From 25 to 27 December 2026 it fell to 4 of 128 bricks at 12 s: held at
/// 40 cm on a clear night, grass never cooled, and what it radiated was taken
/// from the air. Blades trade heat with the coarse air now, bug 85.)
#[test]
fn row4_at_scale_refinement_runs_ahead_of_a_grass_fire_with_coarse_left_over() {
    strip_row4(ROW4_STRIP, "row 4, 25.6 m", 0.2);
}

/// A grass fire saved as it spreads, its ground ahead still coarse, plays on
/// exactly as the fire that was never saved, bricks turning fine before it.
/// A front starts only beside fire (bug 94): whether a cell burnt last tick
/// is its `lit` mark and how far its front has gone is `front`, both in the
/// save, and a brick with either is kept fine.
#[test]
fn a_grass_fire_saved_as_it_spreads_plays_on_the_same() {
    let s = Strip { nx: 192, nz: 16, wind: 1_000, ticks: 0, coarse_from: 3 };
    let mut a = s.sim();
    a.enable_levels(Params::default(), &from_x(&a, s.coarse_from));
    for _ in 0..60 { a.step() }
    let lit = a.world.cells.iter().filter(|c| c.lit).count();
    let fronts = a.world.cells.iter().filter(|c| c.front > 0 && c.front < u16::MAX).count();
    let coarse = |s: &Sim| s.levels.as_ref().unwrap().is_coarse.iter().filter(|&&c| c).count();
    let before = coarse(&a);
    assert!(lit > 0 && fronts > 0 && before > 0, "saved mid-spread with coarse ground ahead: {lit} lit, {fronts} fronts part way, {before} coarse bricks");
    let mut b = fv_core::checkpoint::import(&fv_core::checkpoint::export(&a));
    assert_eq!(a.hash(), b.hash());
    for t in 1..=160 {
        a.step();
        b.step();
        assert_eq!(a.hash(), b.hash(), "tick {t} after the save");
        check(&b, t, false);
    }
    assert!(coarse(&b) < before, "bricks ahead turned fine after the save: {} of {before} still coarse", coarse(&b));
}

/// Row 4 at scale's strip (see above).
const ROW4_STRIP: Strip = Strip { nx: 256, nz: 16, wind: 1_000, ticks: 240, coarse_from: 2 };

/// The same on a 25.6 m strip for 50 s (about 5 min in release): bricks
/// behind the fire go coarse again. The fire runs the strip at about
/// 0.16 m/s in its 1 m/s wind (Cheney, Gould and Catchpole 1998 allow
/// 0.08–0.75 m/s for it, by which height the wind is taken at, and a fire a
/// strip wide runs slower: Cheney and Gould 1995), and its plume reaches
/// the far end by 25 s, so the whole strip is refined for a while and the
/// bar is the coarse share on average ([`LONG_MEAN_SHARE`]; about 26 %).
/// Before issue #36's faster wind, at least 31 % stayed coarse throughout.
#[test]
#[ignore]
fn row4_at_scale_long_strip() {
    strip_row4(Strip { nx: 256, nz: 16, wind: 1_000, ticks: 1_000, coarse_from: 2 }, "row 4, 25.6 m", 0.0);
}

/// Any strip: NX, NZ (cells), WIND (mm/s), TICKS, FROM (brick x), SPARSE
/// (0 or 1), from the environment. A tool, not a test: `cargo run --release
/// -p fv-core --example explore_strip` (which builds this file as a module).
#[allow(dead_code)]
pub fn explore_strip() {
    let v = |k: &str, d: i64| std::env::var(k).ok().map(|s| s.parse().unwrap()).unwrap_or(d);
    let s = Strip { nx: v("NX", 128) as usize, nz: v("NZ", 16) as usize, wind: v("WIND", 1_000), ticks: v("TICKS", 400) as u64, coarse_from: v("FROM", 2) as i32 };
    strip_row4_with(s, "explore", 0.0, v("SPARSE", 0) != 0);
}

/// The sparse pool with every brick resident (a ring wider than the box)
/// gives exactly the whole box's bits: the pool, its window and the ghosts
/// made from kept solids change nothing by themselves.
#[test]
fn the_sparse_pool_holding_every_brick_gives_the_whole_box_bits() {
    let s = Strip { nx: 128, nz: 16, wind: 1_000, ticks: 160, coarse_from: 2 };
    let (mut a, mut b) = (s.sim(), s.sim());
    let start: Vec<bool> = a.world.index.keys.iter().map(|k| k[0] >= s.coarse_from).collect();
    a.enable_levels(Params::default(), &start);
    b.enable_levels(Params { sparse: true, ring: 99, ..Params::default() }, &start);
    for t in 1..=s.ticks {
        a.step();
        b.step();
        check(&b, t, false);
        assert_eq!(a.hash(), b.hash(), "tick {t}: the sparse pool holding every brick differs");
    }
    assert!(a.levels.as_ref().unwrap().coarse_bricks() > 0, "some bricks stay coarse");
}

/// Checkpoints of the sparse pool (its resident bricks, kept solids,
/// window, window flow and light): a fire on a strip, checkpointed at
/// several ticks (mid coarse step and at a step's end, with kept bricks
/// and the window part of the box), carries on with the same bits.
#[test]
fn a_sparse_pool_checkpoint_carries_on_identically() {
    let s = Strip { nx: 128, nz: 16, wind: 1_000, ticks: 0, coarse_from: 2 };
    let mut a = s.sim();
    let start: Vec<bool> = a.world.index.keys.iter().map(|k| k[0] >= s.coarse_from).collect();
    a.enable_levels(Params { sparse: true, ..Params::default() }, &start);
    let (mut mid, mut end) = (0, 0);
    let mut t = 0u64;
    for at in [37u64, 64, 101, 140] {
        while t < at { a.step(); t += 1 }
        let l = a.levels.as_ref().unwrap();
        assert!(!a.world.kept.is_empty() && a.world.bricks() < l.box_bricks(), "tick {t}: some bricks hold only kept solids");
        if l.sub != 0 { mid += 1 } else { end += 1 }
        let bytes = fv_core::checkpoint::export(&a);
        let mut b = fv_core::checkpoint::import(&bytes);
        assert_eq!(a.hash(), b.hash(), "tick {t}: the checkpoint");
        assert_eq!(fv_core::checkpoint::export(&b), bytes, "tick {t}: the checkpoint again");
        for u in 1..=12 {
            a.step();
            b.step();
            t += 1;
            assert_eq!(a.hash(), b.hash(), "tick {u} after the checkpoint at {}", at);
            check(&b, u, false);
        }
    }
    assert!(mid > 0 && end > 0, "checkpoints mid coarse step ({mid}) and at a step's end ({end})");
}

/// Two fires 100 m apart on a 128 m strip, on the sparse pool: each gets
/// its own window (the 100 m between them stay coarse, with no 10 cm
/// cells), and they hold what each holds alone, not the gap between them.
#[test]
fn two_fires_far_apart_get_a_window_each() {
    let s = Strip { nx: 1_280, nz: 16, wind: 1_000, ticks: 0, coarse_from: 2 };
    let run = |fires: &[usize]| -> (Sim, usize) {
        let mut sim = s.sim();
        sim.queue.clear();
        let mut seq = 0;
        for t in 0..100 { for &x0 in fires { for y in 0..Strip::NY { for x in x0..x0 + 2 {
            seq += 1;
            sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: 0, energy: joules(400) } });
        }}}}
        // Coarse except around each fire.
        let start: Vec<bool> = sim.world.index.keys.iter().map(|k| fires.iter().all(|&x0| (k[0] - (x0 / 8) as i32).abs() > 1)).collect();
        sim.enable_levels(Params { sparse: true, ..Params::default() }, &start);
        let mut most = 0;
        for t in 1..=200 {
            sim.step();
            check(&sim, t, false);
            most = most.max(sim.world.bricks());
        }
        (sim, most)
    };
    let (one, most1) = run(&[2]);
    let (_, most1b) = run(&[1_002]);
    let (two, most2) = run(&[2, 1_002]);
    let l = two.levels.as_ref().unwrap();
    assert_eq!(l.windows.len(), 2, "a window per fire: {:?}", l.windows);
    assert_eq!(one.levels.as_ref().unwrap().windows.len(), 1);
    let span = |w: &[[i32; 3]; 2]| (w[1][0] - w[0][0] + 1) as usize;
    // Each window well short of the 125-brick gap: under 30 bricks or a
    // quarter of the gap, whichever is less. (Under 20 until issue #36: with
    // the box's wind as set, the fire's warm, sooty plume, and the
    // refinement it tags, run further downwind; a window reaches 22.)
    let gap = (1_000 - 2) / 8;
    assert!(l.windows.iter().all(|w| span(w) < 30.min(gap / 4)), "neither window spans the gap: {:?}", l.windows);
    assert!(most2 <= most1 + most1b + 4, "two fires hold what each holds alone: {most2} vs {most1} + {most1b}");
    eprintln!("two fires 100 m apart: windows {:?}; most bricks resident {most2} (each alone: {most1}, {most1b}) of {}", l.windows, l.box_bricks());
}

/// A valley's ground (bonded rock and soil under grass) goes coarse on the
/// sparse pool as rigid ground: most of the valley holds no 10 cm cells,
/// while the tree, post, wall, crib and radioactive ore stay refined, and
/// the books stay exact.
#[test]
fn a_valley_s_ground_goes_coarse_on_the_sparse_pool() {
    let v = fv_core::scene::valley(5, 128, 32, 60);
    // An overcast night: the sky as warm as the air, so the ground has no
    // reason to differ from it (a clear night's chill or the sun's warmth
    // are temperature differences the regrid keeps at 10 cm, as it should).
    let mut sim = Sim::new(v.world, Sky { clear: false, ..Sky::NIGHT });
    let n = sim.world.bricks();
    sim.enable_levels(Params { sparse: true, ..Params::default() }, &vec![false; n]);
    // Everything that may go coarse, at once.
    set_coarse(&mut sim, &vec![true; n]);
    let mut ground_coarse = 0;
    for t in 1..=120 {
        sim.step();
        check(&sim, t, false);
    }
    let l = sim.levels.as_ref().unwrap();
    // Bricks holding ground, and those of them coarse (with or without 10 cm cells).
    let mut ground_bricks = 0;
    for g in 0..l.box_bricks() {
        let k = l.gkey(g);
        let mut stone = false;
        match sim.world.index.slot(k) {
            Some(s) => stone = sim.world.cells[s * BRICK_CELLS..(s + 1) * BRICK_CELLS].iter().any(|c| c.substance == STONE || c.substance == SOIL),
            None => sim.world.kept[&k].each(|c, _| stone |= c.substance == STONE || c.substance == SOIL),
        }
        if stone { ground_bricks += 1; if l.is_coarse[g] { ground_coarse += 1 } }
    }
    let n = l.box_bricks();
    eprintln!("valley: {} of {n} bricks coarse, {} resident, {ground_coarse} of {ground_bricks} bricks of ground coarse, {} without 10 cm cells, windows {:?}", l.coarse_bricks(), sim.world.bricks(), sim.world.kept.len(), l.windows);
    assert!(ground_coarse * 2 >= ground_bricks, "most of the ground goes coarse: {ground_coarse} of {ground_bricks} bricks");
    assert!(l.coarse_bricks() * 2 >= n, "most of the valley is coarse: {} of {n}", l.coarse_bricks());
}

/// Row 4 at scale on the sparse pool: only refined bricks and the ring
/// of coarse bricks around them hold 10 cm cells; the same asserts.
#[test]
fn row4_at_scale_on_the_sparse_pool() {
    strip_row4_with(ROW4_STRIP, "row 4, 25.6 m, sparse pool", 0.2, true);
}

/// The 25.6 m strip on the sparse pool (`#[ignore]`d: about 2 min).
#[test]
#[ignore]
fn row4_at_scale_long_strip_on_the_sparse_pool() {
    strip_row4_with(Strip { nx: 256, nz: 16, wind: 1_000, ticks: 1_000, coarse_from: 2 }, "row 4, 25.6 m, sparse pool", 0.0, true);
}

// ───────────────────────────────────────────── commands that change nothing

/// A box with levels (dense, or the sparse pool), bricks from x = 3.2 m
/// coarse, and `cmd` aimed at cell (48, 8, 8) of a coarse brick for 12
/// ticks (`None`: no command). Each tick: which bricks are coarse, how many
/// are resident, and the hash.
fn noop_run(sparse: bool, water: bool, cmd: Option<Command>) -> Vec<(Vec<bool>, usize, u64)> {
    let mut sim = air_box(0);
    if water {
        let subs = sim.world.subs.clone();
        sim.world.set(48, 8, 8, Cell::puddle(CELL_MM, celsius(15), &subs));
        sim.books = fv_core::ledger::Books::open(&sim.world);
    }
    let patch = from_x(&sim, 4);
    sim.enable_levels(Params { sparse, ..Params::default() }, &patch);
    if let Some(c) = cmd { for t in 0..12 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: c }) } }
    (0..24).map(|t| {
        sim.step();
        check(&sim, t + 1, false);
        let l = sim.levels.as_ref().unwrap();
        (l.is_coarse.clone(), sim.world.bricks(), sim.hash())
    }).collect()
}

/// A command that changes nothing is no event (review, 7 Dec): heat of
/// zero, aimed at a coarse brick, neither refines it nor changes a bit, on
/// the dense levels and on the sparse pool.
#[test]
fn a_no_op_heat_command_refines_nothing() {
    for sparse in [false, true] {
        let none = noop_run(sparse, false, None);
        let zero = noop_run(sparse, false, Some(Command::Heat { x: 48, y: 8, z: 8, energy: Energy(0) }));
        assert_eq!(zero, none, "sparse {sparse}");
    }
}

/// Gas aimed at a cell with no room for it (a cell full of water) is no
/// event either: it changes nothing and refines nothing.
#[test]
fn gas_into_a_cell_with_no_room_refines_nothing() {
    for sparse in [false, true] {
        let none = noop_run(sparse, true, None);
        let gas = noop_run(sparse, true, Some(Command::Gas { x: 48, y: 8, z: 8, mass: Mass(1_000) }));
        assert_eq!(gas, none, "sparse {sparse}");
    }
}

/// A coarse cell emptied of its gas (room, but no gas, so no temperature)
/// draws air in from its neighbours as underpressure, in a box as in a
/// generated world (review, 7 Dec: a box's rule held it at "fits" its own
/// mass, so only mixing refilled it). After one coarse step it holds at
/// least a third of its fresh air, and it never overshoots.
#[test]
fn an_emptied_coarse_cell_draws_air_in() {
    let mut sim = air_box(0);
    let patch = from_x(&sim, 4);
    sim.enable_levels(Params { regrid_every: 0, ..Params::default() }, &patch);
    let l = sim.levels.as_mut().unwrap();
    let c = l.cidx(13, 2, 2);
    assert!(!l.covered(c));
    let full: i64 = l.coarse[c][..GASES].iter().sum();
    l.coarse[c] = [0; NF];
    sim.books = fv_core::ledger::Books { start: sim.totals(), ..Default::default() };
    let mut seen = Vec::new();
    for t in 0..8 {
        sim.step();
        check(&sim, t + 1, true);
        if t % 4 == 3 { let l = sim.levels.as_ref().unwrap(); seen.push(l.coarse[c][..GASES].iter().sum::<i64>() as f64 * 100.0 / full as f64) }
    }
    let l = sim.levels.as_ref().unwrap();
    let now: i64 = l.coarse[c][..GASES].iter().sum();
    eprintln!("an emptied coarse cell after 1 and 2 coarse steps: {seen:.1?} % of its air");
    let _ = now;
    // (Before: 9.7 % after one coarse step, held at "fits its own mass";
    // and the coarse flow, reading an emptied cell at 1 mK, poured in 242 %.)
    assert!(seen[0] >= 33.0, "after one coarse step it holds only {:.1} %", seen[0]);
    assert!(seen.iter().all(|&p| p <= 105.0), "it overshoots: {seen:?}");
}

/// Air coming in 8 K warmer over quiet grass warms the air over it by more
/// than the rise tag between regrids, but not the grass: with no fire near,
/// nothing refines (fuel warming up is the fuel solid's, once it is well
/// above the ambient, `levels::RISE_ABOVE_AMBIENT`).
#[test]
fn warm_air_over_quiet_grass_refines_nothing() {
    for sparse in [false, true] {
        let w = World::new(128, Strip::NY, 16, 3, celsius(15));
        let mut sim = Sim::new(w, Sky::NIGHT);
        sim.flow.wind_mean = [1_000, 0];
        let subs = sim.world.subs.clone();
        let grass = Cell::solid_of(GRASS, 1000, 100, celsius(15), &subs);
        for y in 0..Strip::NY { for x in 0..128 { sim.world.set(x, y, 0, grass) } }
        let mut out = sim.world.outside_air;
        out.set_temperature(celsius(23), &subs);
        sim.world.outside_air = out;
        sim.books = fv_core::ledger::Books::open(&sim.world);
        let all = vec![true; sim.world.bricks()];
        sim.enable_levels(Params { sparse, ..Params::default() }, &all);
        let n = sim.levels.as_ref().unwrap().box_bricks();
        let mut most = 0;
        for t in 1..=160 {
            sim.step();
            check(&sim, t, false);
            let l = sim.levels.as_ref().unwrap();
            most = most.max(n - l.coarse_bricks());
        }
        assert_eq!(most, 0, "sparse {sparse}: {most} bricks refined with no fire");
    }
}

// ───────────────────────────────────────────── a person in a closed room

/// A closed stone room, 2.4 m inside (bricks 1–3 each way of a 4 m box),
/// its walls in the outer bricks: those stay 10 cm, the room's air coarse.
fn stone_room() -> Sim {
    let mut w = World::new(40, 40, 40, 3, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 7..33 { for y in 7..33 { for x in 7..33 {
        if [x, y, z].iter().any(|&v| v == 7 || v == 32) { w.set(x, y, z, stone) }
    }}}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    Sim::new(w, Sky::NIGHT)
}

/// The room's air temperature by 40 cm layer, floor up, K above 15 °C
/// (gas temperature weighted by gas room: the coarse cell's own where its
/// brick is coarse).
fn room_layers(sim: &Sim) -> Vec<f64> {
    let w = &sim.world;
    let sides = sim.levels.as_ref().map(|l| l.sides(w));
    let mut out = Vec::new();
    for cz in 2..8 {
        let (mut m, mut tm) = (0f64, 0f64);
        for cy in 2..8 { for cx in 2..8 {
            let k = [(cx / 2) as i32, (cy / 2) as i32, (cz / 2) as i32];
            if let (Some(l), Some(s)) = (sim.levels.as_ref(), sides.as_ref()) {
                if l.is_coarse_key(k) { let c = &s[l.cidx(cx, cy, cz)]; m += c.room as f64; tm += c.room as f64 * c.t as f64; continue }
            }
            for z in cz * R..cz * R + R { for y in cy * R..cy * R + R { for x in cx * R..cx * R + R {
                let c = w.get(x, y, z);
                let room = c.gas_volume_ml(&w.subs) as f64;
                m += room; tm += room * c.gas_temperature().0 as f64;
            }}}
        }}
        out.push((tm / m - celsius(15).0 as f64) / 1e3);
    }
    out
}

/// A person sitting in a closed room (100 W, 30 cm off the floor): at 40 cm,
/// with the warmth spread up its column, the room's air warms as it does
/// all at 10 cm, and the room stays coarse. (The person's share: each run
/// less the same room without them, as the walls and the night settle.)
#[test]
fn a_seated_person_warms_a_closed_room_as_the_box_does() {
    let ticks = 600u64;
    let inside: Vec<bool> = stone_room().world.index.keys.iter().map(|k| k.iter().all(|&v| (1..=3).contains(&v))).collect();
    let run = |coarse: bool, person: bool| {
        let mut sim = stone_room();
        if coarse { sim.enable_levels(Params::default(), &inside) }
        for t in 0..ticks {
            if person { sim.schedule(Scheduled { tick: t, peer: 0, seq: t as u32, command: Command::Heat { x: 20, y: 20, z: 11, energy: joules(5) } }) }
            sim.step();
            if let Some(l) = sim.levels.as_ref() {
                assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {t}");
                assert!(sim.world.index.keys.iter().zip(&inside).all(|(k, &i)| !i || l.is_coarse_key(*k)), "tick {t}: the person refined the room");
            }
        }
        room_layers(&sim)
    };
    let less = |a: Vec<f64>, b: Vec<f64>| a.iter().zip(&b).map(|(x, y)| x - y).collect::<Vec<_>>();
    let f = less(run(false, true), run(false, false));
    let a = less(run(true, true), run(true, false));
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    eprintln!("closed room after {} s, the person's warming of the air by layer floor up: all 10 cm {f:.3?} (mean {:.4} K), coarse {a:.3?} (mean {:.4} K)", ticks / 20, mean(&f), mean(&a));
    assert!((mean(&a) - mean(&f)).abs() <= 0.1 * mean(&f), "the room warms as in the box: {:.4} K against {:.4} K", mean(&a), mean(&f));
}


/// A checkpoint mid coarse step on a sparse pool whose far end is a stone
/// wall along the box's side, with open air in the same 80 cm blocks: the
/// coarse flow's derived data (its shut box sides, which carry no wind
/// there, and the exposure a window reads) comes back as the step worked
/// it out, so the restored pool carries on with the same bits. (Before,
/// the restore left them empty until the next coarse step: issue #36's
/// review.)
#[test]
fn a_checkpoint_beside_a_wall_on_the_box_side_carries_on_identically() {
    let s = Strip { nx: 64, nz: 16, wind: 1_000, ticks: 0, coarse_from: 2 };
    let mut a = s.sim();
    let subs = a.world.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 0, celsius(15), &subs);
    for z in 1..s.nz { for y in 0..Strip::NY { a.world.set(s.nx - 1, y, z, stone) } }
    a.books = fv_core::ledger::Books::open(&a.world);
    let start: Vec<bool> = a.world.index.keys.iter().map(|k| k[0] >= s.coarse_from).collect();
    a.enable_levels(Params { sparse: true, ..Params::default() }, &start);
    let mut t = 0u64;
    for at in [22u64, 47] {
        while t < at { a.step(); t += 1 }
        let l = a.levels.as_ref().unwrap();
        assert!(l.sub != 0, "tick {t}: mid coarse step");
        assert!(l.flow.exposure.shut.iter().any(|&m| m != 0), "tick {t}: a box side shut by the wall");
        let bytes = fv_core::checkpoint::export(&a);
        let mut b = fv_core::checkpoint::import(&bytes);
        assert_eq!(b.levels.as_ref().unwrap().flow.exposure.shut, l.flow.exposure.shut, "tick {t}: the shut sides restored");
        assert_eq!(a.hash(), b.hash(), "tick {t}: the checkpoint");
        assert_eq!(fv_core::checkpoint::export(&b), bytes, "tick {t}: the checkpoint again");
        for u in 1..=12 {
            a.step();
            b.step();
            t += 1;
            assert_eq!(a.hash(), b.hash(), "tick {u} after the checkpoint at {at}");
        }
    }
}

/// Stone ground held at 40 cm under an hour of afternoon sun and an hour of
/// night (a box 0.8 × 0.8 × 1.6 m, every brick coarse), its top on the
/// 40 cm grid (z 0..7) and off it (z 0..5, its top in a 40 cm cell with
/// air): its kept solids, which keep what radiation gives them, trade that
/// heat with each other and with the coarse air beside them, so the
/// ground's top warms and cools by about what 10 cm ground does, without
/// running away, and the air over it takes its share (issue #51's review:
/// with no path but radiation it warmed ~13 K an hour in the sun, and with
/// its own all-ground 40 cm cell as its air it traded none). The books stay
/// exact.
#[test]
fn coarse_ground_in_the_sun_and_at_night_does_not_run_away() {
    // 10 cm ground warms by 3.3 K (its surface 7.1 K) in the hour of sun;
    // about twice that allowed. Kept solids with no heat path but
    // radiation reached 34 K at the surface.
    const BOUND_MK: i64 = 15_000;
    for top in [7usize, 5] {
        for (sky, label) in [(Sky::afternoon(), "sun"), (Sky::NIGHT, "night")] {
            let mut w = World::new(8, 8, 16, 3, celsius(15));
            let subs = w.subs.clone();
            let stone = Cell::solid_of(STONE, 1000, 0, celsius(15), &subs);
            for z in 0..=top { for y in 0..8 { for x in 0..8 { w.set(x, y, z, stone) } } }
            let mut sim = Sim::new(w, sky);
            sim.flow.wind_mean = [0, 0];
            sim.world.tick = 1;
            sim.structure_every = u64::MAX;
            sim.books = fv_core::ledger::Books::open(&sim.world);
            let n = sim.world.bricks();
            sim.enable_levels(Params { regrid_every: 0, ..Params::default() }, &vec![true; n]);
            let ticks = 3_600_000 / fv_core::world::TICK.0 as u64;
            for _ in 0..ticks { sim.step() }
            let c = sim.world.get(4, 4, top);
            let (surf, core) = (c.surface_temperature(&subs).0 - celsius(15).0, c.solid_temperature(&subs).0 - celsius(15).0);
            // The coarse air just over the ground (a ghost holds its 40 cm cell's gas).
            let da = sim.world.get(4, 4, top + 1).gas_temperature().0 - celsius(15).0;
            eprintln!("coarse ground, top z {top}, after an hour ({label}): surface {:+.2} K, core {:+.2} K; the air over it {:+.2} K", surf as f64 / 1e3, core as f64 / 1e3, da as f64 / 1e3);
            assert_eq!((sim.mass_gap(), sim.energy_gap()), (0, 0), "{label}: books");
            assert!(surf.abs() <= BOUND_MK && core.abs() <= BOUND_MK, "top z {top}, {label}: the coarse ground ran away: surface {surf} mK, core {core} mK");
            // The ground warms the air over it in the sun and cools it at
            // night (with no trade, that air stays at 15 °C to the mK).
            assert!(if label == "sun" { da >= 100 } else { da <= -100 }, "top z {top}, {label}: the ground traded no heat with the air ({da} mK)");
        }
    }
}

/// Grass held at 40 cm, in the sun and on a clear night: its blades stay near
/// the air round them, as they do at 10 cm (on soil, 1 m/s of wind, after
/// 20 s). A guard, its limits set once it worked: full grass within 2 °C of
/// that at 10 cm (2.6 before, on a clear night, when it never cooled), a few
/// straws within 4 °C. The sun's half of bug 85 needs a generated world: soak
/// repro `sunlight_alone_wakes_no_meadow`.
#[test]
fn grass_held_at_40_cm_warms_and_cools_as_at_10() {
    for (what, sky) in [("sun", Sky::afternoon()), ("night", Sky::NIGHT)] { for fill in [40, 1_000] {
        let lawn = || {
            let t = celsius(15);
            let mut w = World::new(64, 16, 16, 11, t);
            let subs = w.subs.clone();
            for y in 0..16 { for x in 0..64 {
                w.set(x, y, 0, Cell::solid_of(SOIL, 1_000, 150, t, &subs));
                w.set(x, y, 1, Cell::solid_of(GRASS, fill, 100, t, &subs));
            }}
            let mut s = Sim::new(w, sky);
            s.flow.wind_mean = [1_000, 0];
            s
        };
        let (mut fine, mut held) = (lawn(), lawn());
        let start: Vec<bool> = held.world.index.keys.iter().map(|_| true).collect();
        held.enable_levels(Params::default(), &start);
        let blades = |s: &Sim| { let v: Vec<f64> = (0..16).flat_map(|y| (32..64).map(move |x| (x, y))).map(|(x, y)| s.world.get(x, y, 1).surface_temperature(&s.world.subs).celsius_f64()).collect(); v.iter().sum::<f64>() / v.len() as f64 };
        for t in 1..=400 { fine.step(); held.step(); check(&held, t, false) }
        assert!(held.levels.as_ref().unwrap().coarse_bricks() > 0, "still coarse");
        let (f, h) = (blades(&fine), blades(&held));
        eprintln!("{what}, {fill} ‰ of a full cell: blades {f:.2} °C at 10 cm, {h:.2} held at 40 cm");
        assert!((f - h).abs() <= if fill == 1_000 { 2.0 } else { 4.0 }, "{what}, {fill} ‰: blades {f:.2} °C at 10 cm, {h:.2} held at 40 cm");
    }}
}
