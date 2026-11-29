//! The Appendix C scenes for spike B, shared by `cargo run --bin spikeb`
//! (which prints the tables) and `tests/spike_b.rs` (which asserts them).
use crate::levels::*;
use std::time::Instant;

pub const AMP: i64 = 90_000; // peak face speed ≈ 0.3 m/s
pub const PERIOD: u64 = 40; // the roll swings back and forth every 8 s
pub const EDGE_BX: usize = 6; // level edge at x = 4.8 m (fine x < 48)

/// One run, with its books checked after every coarse step.
pub struct Run {
    pub sim: Sim,
    /// Worst |total − initial| over the run, per field.
    pub field_gap: [i128; NF],
    pub mass_gap: i128,
    pub energy_gap: i128,
    pub min: i64,
    pub ms: u128,
    pub refined: (usize, usize),
    pub hashes: Vec<u64>,
}

pub fn run_from(mut sim: Sim, steps: u64, mut at: impl FnMut(&mut Sim)) -> Run {
    let t0 = sim.totals();
    let (m0, e0) = sim.books();
    let mut r = Run { sim: sim.clone(), field_gap: [0; NF], mass_gap: 0, energy_gap: 0, min: sim.min_value(), ms: 0, refined: (usize::MAX, 0), hashes: vec![] };
    let start = Instant::now();
    for _ in 0..steps {
        at(&mut sim);
        sim.step();
        let t = sim.totals();
        for f in 0..NF { r.field_gap[f] = r.field_gap[f].max((t[f] - t0[f]).abs()) }
        let (m, e) = sim.books();
        r.mass_gap = r.mass_gap.max((m - m0).abs());
        r.energy_gap = r.energy_gap.max((e - e0).abs());
        r.min = r.min.min(sim.min_value());
        let n = sim.refined_bricks();
        r.refined = (r.refined.0.min(n), r.refined.1.max(n));
        r.hashes.push(sim.hash());
    }
    r.ms = start.elapsed().as_millis();
    r.sim = sim;
    r
}
pub fn run(p: Params, init: &dyn Fn(usize, usize, usize) -> Cell, steps: u64) -> Run { run_from(Sim::new(p, init), steps, |_| {}) }

// ---------------------------------------------------------------- scenes

pub fn soot_init(x: usize, y: usize, z: usize) -> Cell {
    let mut c = air(x, y, z, false);
    if (8..16).contains(&x) && (12..20).contains(&y) && z < 8 { c[SOOT] = 1_000_000 }
    c
}
pub fn heat_init(x: usize, y: usize, z: usize) -> Cell {
    let mut c = air(x, y, z, false);
    if (40..48).contains(&x) && (12..20).contains(&y) && (12..20).contains(&z) { c[HEAT] = 1_000_000 * CAP }
    c
}
pub fn fire_init(x: usize, y: usize, z: usize) -> Cell {
    let mut c = air(x, y, z, true);
    if (4..8).contains(&x) && (12..20).contains(&y) && z < 2 { c[HEAT] = 1_000_000 * CAP }
    c
}
/// A static field with 10 cm detail and awkward remainders.
pub fn noise_init(x: usize, y: usize, z: usize) -> Cell {
    let h = |f: u64| { let mut v = (x as u64) | (y as u64) << 16 | (z as u64) << 32 | f << 48; v ^= v >> 33; v = v.wrapping_mul(0xff51afd7ed558ccd); v ^= v >> 33; v = v.wrapping_mul(0xc4ceb9fe1a85ec53); v ^ (v >> 33) };
    [T_AMB * CAP + (h(0) % 50_000_000) as i64, O2_AIR + (h(1) % 9_973) as i64, (h(2) % 1_000_003) as i64 * ((x / 8) % 2) as i64, (h(3) % 77) as i64, if z == 0 { (h(4) % 200_000) as i64 } else { 0 }]
}

pub fn moving(p: Params) -> Params { Params { flow_amp: AMP, period: PERIOD, ..p } }
pub fn fixed(b: Vec<bool>) -> Params { Params { fixed: b, ..Params::default() } }
pub fn adaptive(t_spread: i64, soot_spread: i64) -> Params {
    Params { fixed: vec![false; NB], tags: Some(Tags { t_spread, soot_spread }), regrid_every: 2, keep: 3, ..Params::default() }
}
pub fn fire(p: Params) -> Params { Params { react: true, ..moving(p) } }

/// Fuel-bearing coarse cells (bottom row) right of the level edge.
pub fn far_fuel_cells() -> Vec<usize> {
    (0..NC).filter(|&c| { let (x, _, z) = cxyz(c); z == 0 && x >= EDGE_BX * CPB }).collect()
}

/// Ignition outcome over the far fuel cells against a reference.
#[derive(Debug, Clone, Copy, Default)]
pub struct Ignition {
    pub cells: usize,
    pub lit_ref: usize,
    pub lit: usize,
    /// Mean delay in coarse steps over cells lit in both (+ = later than reference).
    pub mean_delay: f64,
    pub max_delay: i64,
    pub min_delay: i64,
}
pub fn ignition(a: &Sim, r: &Sim) -> Ignition {
    let cells = far_fuel_cells();
    let mut g = Ignition { cells: cells.len(), max_delay: i64::MIN, min_delay: i64::MAX, ..Default::default() };
    let (mut n, mut s) = (0, 0i64);
    for &c in &cells {
        let (ta, tr) = (a.ignition[c], r.ignition[c]);
        if tr != u64::MAX { g.lit_ref += 1 }
        if ta != u64::MAX { g.lit += 1 }
        if ta != u64::MAX && tr != u64::MAX {
            let d = ta as i64 - tr as i64;
            n += 1; s += d; g.max_delay = g.max_delay.max(d); g.min_delay = g.min_delay.min(d);
        }
    }
    g.mean_delay = if n == 0 { 0.0 } else { s as f64 / n as f64 };
    if n == 0 { g.max_delay = 0; g.min_delay = 0 }
    g
}
/// When the first far fuel cell lit (coarse step), or None.
pub fn first_far_ignition(s: &Sim) -> Option<u64> { far_fuel_cells().iter().map(|&c| s.ignition[c]).filter(|&t| t != u64::MAX).min() }
/// Fuel burnt as a share of the reference's, ppm.
pub fn burnt_ratio_ppm(a: &Sim, r: &Sim, fuel0: i128) -> i64 {
    let (ba, br) = (fuel0 - a.totals()[FUEL], fuel0 - r.totals()[FUEL]);
    if br == 0 { 0 } else { (ba * 1_000_000 / br) as i64 }
}

// ---------------------------------------------------------------- remainder bias

/// Mean remainder moment per parent along each axis, over `n` flat parents
/// with values from a fixed sequence: Σ_k alloc_k · offset_k (offsets −3, −1,
/// 1, 3 eighths of a coarse cell). An unbiased allocation averages ~0.
pub fn remainder_moment(mode: Remainder, n: usize) -> [f64; 3] {
    let mut m = [0i64; 3];
    let mut s = 0x1234_5678u64;
    for i in 0..n {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let p = (s >> 20) as i64 % 10_000_000;
        let gc = [(i % 64) * 4, ((i / 64) % 64) * 4, (i / 4096) * 4];
        let kids = prolong(p, [(None, None); 3], gc, i % NF, mode);
        for (k, v) in kids.iter().enumerate() {
            let o = [(k % 4) as i64 * 2 - 3, ((k / 4) % 4) as i64 * 2 - 3, (k / 16) as i64 * 2 - 3];
            for a in 0..3 { m[a] += v * o[a] }
        }
    }
    [m[0] as f64 / n as f64, m[1] as f64 / n as f64, m[2] as f64 / n as f64]
}

// ---------------------------------------------------------------- matrix rows

/// A run summarised against a reference.
#[derive(Debug, Clone)]
pub struct Row {
    pub name: String,
    pub field_gap: [i128; NF],
    pub mass_gap: i128,
    pub energy_gap: i128,
    pub min: i64,
    pub soot: Err,
    pub temp: (i64, i64),
    pub ign: Ignition,
    pub first_far: Option<u64>,
    pub burnt_ppm: i64,
    pub cell_steps: u64,
    pub ms: u128,
    pub refined: (usize, usize),
    pub regrids: u64,
    pub hash: u64,
    pub steps: u64,
}
pub fn row(name: &str, a: &Run, r: &Sim, fuel0: i128) -> Row {
    Row {
        name: name.into(), field_gap: a.field_gap, mass_gap: a.mass_gap, energy_gap: a.energy_gap, min: a.min,
        soot: field_error(&a.sim, r, SOOT), temp: temp_error(&a.sim, r), ign: ignition(&a.sim, r), first_far: first_far_ignition(&a.sim),
        burnt_ppm: burnt_ratio_ppm(&a.sim, r, fuel0), cell_steps: a.sim.cell_steps(), ms: a.ms, refined: a.refined, regrids: a.sim.regrids_changed, hash: a.sim.hash(), steps: a.hashes.len() as u64,
    }
}

/// Four standard runs of one scene: uniform 10 cm, AMR with a fixed patch
/// left of the edge, the same without refluxing, uniform 40 cm.
pub fn four_ways(p: Params, init: &dyn Fn(usize, usize, usize) -> Cell, steps: u64, extra: Vec<(&str, Params)>) -> (Run, Vec<Row>) {
    let fuel0 = Sim::new(Params::default(), init).totals()[FUEL];
    let r = run(Params { fixed: all_bricks(), ..p.clone() }, init, steps);
    let mut rows = vec![row("uniform 10 cm (reference)", &r, &r.sim, fuel0)];
    let mut runs = vec![
        ("AMR, patch left of edge, refluxed", Params { fixed: left_bricks(EDGE_BX), ..p.clone() }),
        ("AMR, patch left of edge, not refluxed", Params { fixed: left_bricks(EDGE_BX), reflux: false, ..p.clone() }),
    ];
    runs.extend(extra);
    runs.push(("uniform 40 cm", Params { fixed: vec![false; NB], ..p.clone() }));
    for (n, q) in runs { let a = run(q, init, steps); rows.push(row(n, &a, &r.sim, fuel0)) }
    (r, rows)
}

pub const SOOT_STEPS: u64 = 100;
pub const HEAT_STEPS: u64 = 100;
pub const FIRE_STEPS: u64 = 120;

pub fn soot_rows() -> Vec<Row> { four_ways(moving(Params::default()), &soot_init, SOOT_STEPS, vec![]).1 }
pub fn heat_rows() -> Vec<Row> { four_ways(Params::default(), &heat_init, HEAT_STEPS, vec![]).1 }
pub fn fire_rows() -> Vec<Row> {
    four_ways(fire(Params::default()), &fire_init, FIRE_STEPS, vec![("AMR, adaptive (follows the fire)", fire(adaptive(10_000, 2_000)))]).1
}

/// Soot share (ppm) right of the edge in a run's final state.
pub fn soot_right_ppm(s: &Sim) -> i64 {
    let (mut a, mut t) = (0i128, 0i128);
    for c in 0..NC { let v = s.coarse[c][SOOT] as i128; t += v; if cxyz(c).0 >= EDGE_BX * CPB { a += v } }
    if t == 0 { 0 } else { (a * 1_000_000 / t) as i64 }
}

/// Row 1: refine–coarsen cycles on a static field.
pub struct Cycles {
    pub cycles: usize,
    pub worst_total_gap: i128,
    pub coarse_changed: usize,
    pub hash_after_1: u64,
    pub hash_after_n: u64,
    pub detail_lost_mk: i64,
    pub moment_fair: [f64; 3],
    pub moment_index: [f64; 3],
}
pub fn cycles(n: usize) -> Cycles {
    let left = left_bricks(EDGE_BX);
    let shifted: Vec<bool> = (0..NB).map(|b| (2..2 + EDGE_BX).contains(&bxyz(b).0)).collect();
    let none = vec![false; NB];
    let mut s = Sim::new(fixed(left.clone()), &noise_init);
    let start = s.clone();
    let (c0, t0) = (s.coarse.clone(), s.totals());
    let mut out = Cycles { cycles: n, worst_total_gap: 0, coarse_changed: 0, hash_after_1: 0, hash_after_n: 0, detail_lost_mk: 0, moment_fair: [0.0; 3], moment_index: [0.0; 3] };
    for k in 0..n {
        for want in [&none, &shifted, &none, &left] {
            s.set_refined(want);
            let t = s.totals();
            for f in 0..NF { out.worst_total_gap = out.worst_total_gap.max((t[f] - t0[f]).abs()) }
            if s.coarse != c0 { out.coarse_changed += 1 }
        }
        if k == 0 { out.hash_after_1 = s.hash(); out.detail_lost_mk = fine_temp_error(&s, &start) }
    }
    out.hash_after_n = s.hash();
    out.moment_fair = remainder_moment(Remainder::Fair, 200_000);
    out.moment_index = remainder_moment(Remainder::IndexOrder, 200_000);
    out
}

/// Row 5: the fire scene at 10 cm, but the half right of the edge is held at
/// 40 cm from `off` to `on` coarse steps (while the front reaches it), then
/// refined again. Against the continuously fine reference.
pub const REACT_OFF: u64 = 30;
pub const REACT_ON: u64 = 70;
pub fn reactivation() -> (Row, Row) {
    let p = fire(fixed(all_bricks()));
    let fuel0 = Sim::new(Params::default(), &fire_init).totals()[FUEL];
    let r = run(p.clone(), &fire_init, FIRE_STEPS);
    let left = left_bricks(EDGE_BX);
    let a = run_from(Sim::new(p.clone(), &fire_init), FIRE_STEPS, |s| {
        if s.t == REACT_OFF { s.set_refined(&left) }
        if s.t == REACT_ON { s.set_refined(&all_bricks()) }
    });
    // The same, stopped just before re-entry, to see the error the coarse spell built.
    let rr = run(p.clone(), &fire_init, REACT_ON);
    let b = run_from(Sim::new(p, &fire_init), REACT_ON, |s| { if s.t == REACT_OFF { s.set_refined(&left) } });
    (row("at re-entry (t = 14 s)", &b, &rr.sim, fuel0), row("end (t = 24 s), 10 s after re-entry", &a, &r.sim, fuel0))
}

/// Row 6: AMR following a moving plume, regridding every 1, 2 or 3 coarse
/// steps; and the first one run twice.
pub fn regrid_rows() -> (Vec<Row>, bool) {
    let fuel0 = 0;
    let r = run(moving(fixed(all_bricks())), &soot_init, SOOT_STEPS);
    let mut rows = vec![];
    let mut first_hashes = vec![];
    for every in [2u64, 1, 3] {
        let p = Params { regrid_every: every, ..moving(adaptive(1_000_000_000, 2_000)) };
        let a = run(p, &soot_init, SOOT_STEPS);
        if every == 2 { first_hashes = a.hashes.clone() }
        rows.push(row(&format!("AMR, regrid every {every} coarse steps"), &a, &r.sim, fuel0));
    }
    let again = run(Params { regrid_every: 2, ..moving(adaptive(1_000_000_000, 2_000)) }, &soot_init, SOOT_STEPS);
    let fixed_patch = run(moving(fixed(left_bricks(EDGE_BX))), &soot_init, SOOT_STEPS);
    rows.push(row("no regrid (patch left of edge)", &fixed_patch, &r.sim, fuel0));
    for s in [2_000, 200] {
        let sp = run(Params { mode: Mode::Sparse, ..moving(adaptive(1_000_000_000, s)) }, &soot_init, SOOT_STEPS);
        rows.push(row(&format!("sparse 10 cm, wake at {} µg soot spread", s), &sp, &r.sim, fuel0));
    }
    rows.insert(0, row("uniform 10 cm (reference)", &r, &r.sim, fuel0));
    (rows, again.hashes == first_hashes)
}

/// Row 7: the adaptive fire run in different brick orders and partitions.
pub fn order_hashes(steps: u64) -> Vec<(String, Vec<u64>)> {
    let base = fire(adaptive(10_000, 2_000));
    let variants: Vec<(String, Params)> = vec![
        ("canonical, 1 thread".into(), base.clone()),
        ("reverse, 1 thread".into(), Params { order: Order::Reverse, ..base.clone() }),
        ("shuffled, 1 thread".into(), Params { order: Order::Shuffled(7), ..base.clone() }),
        ("canonical, 3 threads".into(), Params { threads: 3, ..base.clone() }),
        ("shuffled, 4 threads".into(), Params { order: Order::Shuffled(99), threads: 4, ..base.clone() }),
    ];
    variants.into_iter().map(|(n, p)| (n, run(p, &fire_init, steps).hashes)).collect()
}

/// A5: AMR against sparse uniform 10 cm bricks (asleep bricks are not
/// stepped), on the fire scene, over a sweep of tagging thresholds.
pub fn a5_rows() -> Vec<Row> {
    let fuel0 = Sim::new(Params::default(), &fire_init).totals()[FUEL];
    let r = run(fire(fixed(all_bricks())), &fire_init, FIRE_STEPS);
    let mut rows = vec![row("uniform 10 cm (reference)", &r, &r.sim, fuel0)];
    for (n, p) in [("AMR, tag at 10 K / 2 mg, 2-brick buffer", Params { buffer: 2, ..fire(adaptive(10_000, 2_000)) }),
                   ("AMR, tag at 2 K / 20 µg, 2-brick buffer", Params { buffer: 2, ..fire(adaptive(2_000, 20)) })] {
        let a = run(p, &fire_init, FIRE_STEPS);
        rows.push(row(n, &a, &r.sim, fuel0));
    }
    for (t, s) in [(2_000, 500), (10_000, 2_000), (50_000, 10_000), (200_000, 50_000)] {
        let a = run(fire(adaptive(t, s)), &fire_init, FIRE_STEPS);
        rows.push(row(&format!("AMR, tag at {} K / {} µg", t / 1000, s), &a, &r.sim, fuel0));
        let b = run(Params { mode: Mode::Sparse, ..fire(adaptive(t, s)) }, &fire_init, FIRE_STEPS);
        rows.push(row(&format!("sparse 10 cm, wake at {} K / {} µg", t / 1000, s), &b, &r.sim, fuel0));
    }
    let c = run(fire(Params::default()), &fire_init, FIRE_STEPS);
    rows.push(row("uniform 40 cm", &c, &r.sim, fuel0));
    rows
}
