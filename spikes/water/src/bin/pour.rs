//! Spike 2: a 10 cm pour into a basin across a 40 cm level edge.
//!
//! `cargo run --release --bin pour`
//!
//! A closed 6.4 × 3.2 m basin with a 1 % fall towards +x, a 3 cm ridge
//! across it at x = 4 m (with a 40 cm notch), and 0–12 mm bumps every
//! 10 cm. 2 L/s is poured into one 10 cm column for 60 s (120 L), then the
//! water settles for 14 minutes. Runs:
//! - `10 cm`: 10 cm everywhere (the reference), 50 ms steps;
//! - `two levels`: 40 cm everywhere with exact 16-strip stage curves, plus a
//!   1.6 m fine patch around the pour; 200 ms coarse steps, 4 fine substeps,
//!   Berger–Colella refluxing;
//! - `40 cm`: 40 cm only, the pour into the coarse column;
//! - each coarse run again with dead storage derived from the 10 cm ground
//!   (`Grid::with_dead_storage`).
//! Books are checked every step.

use std::time::Instant;
use water::levels::TwoLevel;
use water::Grid;

const NX: usize = 64;
const NY: usize = 32;
/// Arrival: a 40 cm block holds a litre (≈ 6 mm over it).
const ONE_L: i64 = 1_000_000_000;
const POUR_UG: i64 = 100_000_000; // per 50 ms: 2 L/s
const POUR: (usize, usize) = (12, 16);
const POUR_MS: i64 = 60_000;
const TOTAL_MS: i64 = 900_000;
const PROBES: [(&str, usize, usize); 3] = [("behind the ridge (3.5 m)", 35, 16), ("past the notch (4.5 m)", 45, 16), ("far end (6.2 m)", 62, 16)];
const PATCH: [usize; 4] = [1, 2, 4, 4];

fn ground() -> Vec<i64> {
    let mut z = Vec::with_capacity(NX * NY);
    for y in 0..NY { for x in 0..NX {
        let mut h = 100_000 - 1_000 * x as i64; // 1 % fall
        if x == 40 && !(14..18).contains(&y) { h += 30_000 } // the ridge, notched
        h += bump() * ((x * 7 + y * 13) % 5) as i64; // bumps
        z.push(h);
    }}
    z
}

struct Out { name: String, arrive: [Option<i64>; 3], snaps: Vec<Vec<i64>>, column_steps: u64, wall: f64, extra: String }

fn blocks(m: &[i64], nx: usize, f: usize) -> Vec<i64> {
    let (bx, by) = (nx / f, m.len() / nx / f);
    let mut b = vec![0; bx * by];
    for (c, v) in m.iter().enumerate() { b[(c / nx / f) * bx + (c % nx) / f] += v }
    b
}

fn probe_blocks(b: &[i64], arrive: &mut [Option<i64>; 3], ms: i64) {
    for (k, p) in PROBES.iter().enumerate() { if arrive[k].is_none() && b[(p.2 / 4) * (NX / 4) + p.1 / 4] > ONE_L { arrive[k] = Some(ms) } }
}

fn coarse_grid(z: &[i64], dead: bool) -> Grid {
    let g = Grid::from_samples(NX / 4, NY / 4, 4, z, 400, 16, 4);
    if dead { g.with_dead_storage(z, 4, 100 * 100) } else { g }
}

fn run_fine(z: &[i64]) -> Out {
    let mut g = Grid::from_samples(NX, NY, 1, z, 100, 1, 1);
    let l0 = g.ledger();
    let (mut arrive, mut snaps) = ([None; 3], vec![]);
    let t = Instant::now();
    let mut ms = 0;
    while ms < TOTAL_MS {
        if ms < POUR_MS { g.inject(POUR.1 * NX + POUR.0, POUR_UG) }
        g.step(50);
        ms += 50;
        assert_eq!(g.ledger(), l0);
        assert_eq!(g.first_negative(), None);
        let b = blocks(&g.m, NX, 4);
        probe_blocks(&b, &mut arrive, ms);
        if ms % 60_000 == 0 { snaps.push(b) }
    }
    Out { name: "10 cm".into(), arrive, snaps, column_steps: g.stats.cell_steps, wall: t.elapsed().as_secs_f64(), extra: String::new() }
}

fn run_two(z: &[i64], dead: bool) -> Out {
    let coarse = coarse_grid(z, dead);
    let fz: Vec<i64> = (0..16).flat_map(|y| (0..16).map(move |x| (x, y))).map(|(x, y)| z[(PATCH[1] * 4 + y) * NX + PATCH[0] * 4 + x]).collect();
    let fine = Grid::from_samples(16, 16, 1, &fz, 100, 1, 1);
    let (fi, fj) = (POUR.0 - PATCH[0] * 4, POUR.1 - PATCH[1] * 4);
    let mut two = TwoLevel { coarse, fine, r: 4, patch: PATCH, pour: Some((fj * 16 + fi, POUR_UG)), poured: 0, register_total: 0, limited: 0 };
    two.restrict();
    let l0 = two.ledger();
    let (mut arrive, mut snaps) = ([None; 3], vec![]);
    let t = Instant::now();
    let mut ms = 0;
    while ms < TOTAL_MS {
        if ms >= POUR_MS { two.pour = None }
        two.step(200);
        ms += 200;
        assert_eq!(two.ledger(), l0, "two-level books at {ms} ms");
        assert_eq!(two.first_negative(), None);
        probe_blocks(&two.coarse.m, &mut arrive, ms);
        if ms % 60_000 == 0 { snaps.push(two.coarse.m.clone()) }
    }
    let steps = (TOTAL_MS / 200) as u64 * ((NX * NY / 16) as u64 + 4 * 256);
    Out { name: format!("two levels{}", if dead { " + dead storage" } else { "" }), arrive, snaps, column_steps: steps, wall: t.elapsed().as_secs_f64(),
        extra: format!("{:.1} L net crossed the level edge through the register; fine edge faces cut back by a coarse allowance {} times", two.register_total as f64 / 1e9, two.limited) }
}

fn run_coarse(z: &[i64], dead: bool) -> Out {
    let mut g = coarse_grid(z, dead);
    let l0 = g.ledger();
    let (mut arrive, mut snaps) = ([None; 3], vec![]);
    let t = Instant::now();
    let mut ms = 0;
    while ms < TOTAL_MS {
        if ms < POUR_MS { g.inject((POUR.1 / 4) * (NX / 4) + POUR.0 / 4, 4 * POUR_UG) }
        g.step(200);
        ms += 200;
        assert_eq!(g.ledger(), l0);
        assert_eq!(g.first_negative(), None);
        probe_blocks(&g.m, &mut arrive, ms);
        if ms % 60_000 == 0 { snaps.push(g.m.clone()) }
    }
    let dead_l = g.dead.iter().sum::<i64>() as f64 / 1e9;
    Out { name: format!("40 cm{}", if dead { " + dead storage" } else { "" }), arrive, snaps, column_steps: g.stats.cell_steps, wall: t.elapsed().as_secs_f64(),
        extra: if dead { format!("dead storage derived from the 10 cm ground: {dead_l:.1} L over the basin") } else { String::new() } }
}

fn main() {
    let z = ground();
    let runs = [run_fine(&z), run_two(&z, false), run_coarse(&z, false), run_two(&z, true), run_coarse(&z, true)];
    let f = &runs[0];
    println!("## Pour across a level edge: 120 L into one 10 cm column, closed basin\n");
    println!("Books: exact at every step in every run (ledger unchanged, nothing negative).\n");
    for r in &runs { if !r.extra.is_empty() { println!("- {}: {}", r.name, r.extra) } }
    print!("\n| |"); for r in &runs { print!(" {} |", r.name) } println!();
    print!("|---|"); for _ in &runs { print!("---|") } println!();
    let s = |a: Option<i64>| a.map(|v| format!("{:.1} s", v as f64 / 1000.0)).unwrap_or("never".into());
    for (k, p) in PROBES.iter().enumerate() { print!("| arrival {} |", p.0); for r in &runs { print!(" {} |", s(r.arrive[k])) } println!() }
    for k in [0usize, 1, 4, 9, 14] {
        let tot: i64 = f.snaps[k].iter().sum();
        print!("| L1 vs 10 cm at {} s |", (k + 1) * 60);
        for r in &runs { print!(" {:.1} % |", 100.0 * r.snaps[k].iter().zip(&f.snaps[k]).map(|(a, b)| (a - b).abs()).sum::<i64>() as f64 / tot as f64) }
        println!();
    }
    let band = |m: &Vec<i64>| -> [f64; 4] {
        let mut b = [0.0; 4];
        for (c, v) in m.iter().enumerate() { let x = c % (NX / 4); b[if x < 3 { 0 } else if x < 10 { 1 } else if x < 15 { 2 } else { 3 }] += *v as f64 / 1e9 }
        b
    };
    let last = f.snaps.len() - 1;
    for (bi, name) in ["0–1.2 m", "1.2–4 m (slope to the ridge)", "4–6 m", "6–6.4 m (end pool)"].iter().enumerate() {
        print!("| litres at rest, {name} |"); for r in &runs { print!(" {:.1} |", band(&r.snaps[last])[bi]) } println!();
    }
    print!("| column-steps |"); for r in &runs { print!(" {:.2} M |", r.column_steps as f64 / 1e6) } println!();
    print!("| wall (1 thread-ish, tiny grid) |"); for r in &runs { print!(" {:.2} s |", r.wall) } println!();
    println!("\nL1 is per 40 cm block, as a share of the water. Arrival: the block holds 1 L.");
}

/// Bump step in µm (0–4 steps): 3 mm, or `POUR_BUMP_UM` (0 for a smooth basin).
fn bump() -> i64 { std::env::var("POUR_BUMP_UM").ok().and_then(|v| v.parse().ok()).unwrap_or(3_000) }
