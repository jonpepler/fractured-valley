//! Three to five fires in a windy valley: on each tick that windows share a
//! flow, saves the world, loads it, compares the two, then plays both a tick
//! and compares again. It found WO31 bugs 117, 118 and 119 in an afternoon.
//!
//! `RAYON_NUM_THREADS=1 cargo run --release -p fv-soak --example touchsaves -- SEED MINUTES`,
//! one a core. A line a scene (`FAIL`, `PANIC`), the totals last. `odd`: saves
//! where the shared flow isn't held by the first window (bug 116). A scene
//! takes 20 to 60 s; the same seed always plays the same scene.
use fv_core::{checkpoint, gen::{Edits, Generator, Params as GenParams}, levels::Params, rad::Sky, sim::{Command, Fill, Scheduled, Sim}, substance::*, units::*};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut seed, mins): (u64, f64) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let t0 = std::time::Instant::now();
    let g = Generator::new(7, GenParams { lake_tile: 1_024, tile_margin: 256, ..GenParams::default() });
    std::panic::set_hook(Box::new(|_| {}));
    let (mut tot, mut nsc, mut notfirst_sc) = ([0u64; 4], 0, 0);
    while t0.elapsed().as_secs_f64() < mins * 60. {
        let r = std::panic::catch_unwind(|| scene(&g, seed));
        nsc += 1;
        match r {
            Ok((v, line)) => { for k in 0..4 { tot[k] += v[k] } if v[1] > 0 { notfirst_sc += 1 } println!("{seed}\t{}\t{line}", if v[2] + v[3] > 0 { "FAIL" } else { "ok" }) }
            Err(e) => println!("{seed}\tPANIC\t{}", e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()),
        }
        seed += 1;
    }
    println!("{nsc} scenes, next seed {seed}: {} saves with a shared flow, {} of them held by a window that isn't the first (in {notfirst_sc} scenes), {} refused, {} differ", tot[0], tot[1], tot[2], tot[3]);
}
fn scene(g: &Generator, seed: u64) -> ([u64; 4], String) {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x116;
    let mut rnd = |n: u64| { s ^= s << 13; s ^= s >> 7; s ^= s << 17; (s >> 11) % n };
    let n = 16 + 4 * rnd(3) as i32;
    let c = [(g.params().valley_x / 8) as i32 + rnd(60) as i32 - 20, rnd(60) as i32];
    let spans: Vec<(i32, i32)> = (c[1]..c[1] + n).flat_map(|by| (c[0]..c[0] + n).map(move |bx| (bx, by))).map(|(bx, by)| g.column_span(bx, by)).collect();
    let (lo, hi) = (spans.iter().map(|s| s.0).min().unwrap(), spans.iter().map(|s| s.1).max().unwrap());
    let w = g.pool(Edits::new(), [c[0], c[1], lo], [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, if rnd(3) == 0 { Sky::moon() } else { Sky::afternoon() });
    let top = |x: i64, y: i64| g.height(c[0] as i64 * 8 + x, c[1] as i64 * 8 + y) + 1 - lo as i64 * 8;
    let side = n as u64 * 8 - 6;
    let fires = 3 + rnd(3);
    let (mut seq, mut fine) = (0, Vec::new());
    for f in 0..fires {
        let (x0, y0) = (rnd(side) as i64, rnd(side) as i64);
        let (from, long, wide) = (if f == 0 { 0 } else { rnd(16) }, 8 + rnd(24), 1 + rnd(4) as i64);
        for dy in 0..wide { for dx in 0..wide {
            let [x, y, z] = [x0 + dx, y0 + dy, top(x0, y0)];
            for tick in from..from + long { seq += 1; sim.schedule(Scheduled { tick, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(400) } }); }
            let k = [x, y, z].map(|v| (v / 8) as i32);
            if f == 0 && !fine.contains(&k) { fine.push(k) }
        }}
    }
    for _ in 0..rnd(4) {
        let (x, y) = (rnd(side) as i64, rnd(side) as i64);
        let z = top(x, y);
        let fill = match rnd(3) { 0 => Fill::Water { um: 40_000 }, 1 => Fill::Solid { substance: WOOD, moisture: 120, bonds: 0 }, _ => Fill::Solid { substance: STONE, moisture: 0, bonds: 0 } };
        seq += 1;
        sim.schedule(Scheduled { tick: rnd(36), peer: 0, seq, command: Command::Put { x: x as u16, y: y as u16, z: z as u16, fill, t: celsius(15) } });
    }
    let wind = [rnd(9000) as i64 - 4500, rnd(9000) as i64 - 4500];
    sim.flow.wind_mean = wind;
    sim.flow.wind_now = Some(wind);
    // (`split` 99 cuts windows as eagerly as it can; the game's own in one scene of three.)
    let split = if rnd(3) == 0 { Params::default().split } else { 99 };
    sim.enable_levels_gen(Params { split, ..Params::default() }, &fine);
    let (mut v, mut why, mut most) = ([0u64; 4], String::new(), 0);
    // (The world loaded last tick, to play on beside this one.)
    let mut beside: Option<Sim> = None;
    for _ in 0..40 {
        sim.step();
        if let Some(mut b) = beside.take() {
            b.step();
            let bad = if b.hash() != sim.hash() { Some("plays on another way") } else if b.outside_light != sim.outside_light { Some("hands on other firelight") } else { None };
            if let Some(m) = bad { v[3] += 1; if why.is_empty() { why = format!("tick {}: {m}", sim.world.tick) } }
        }
        let Some(e) = sim.flow.edge.as_ref() else { continue };
        most = most.max(e.others.len() + 1);
        if sim.bodies.in_flight() || !e.others.iter().any(|o| o.vel.is_empty()) { continue }
        let odd = e.others.iter().any(|o| o.edge.as_ref().unwrap().core.is_none() && e.others.iter().any(|q| q.vel.is_empty() && { let (a, b) = (q.edge.as_ref().unwrap(), o.edge.as_ref().unwrap()); let n = [o.cx, o.cy, o.cz]; a.core.is_some_and(|c| (0..3).all(|k| c[0][k] >= b.origin[k] && c[1][k] <= b.origin[k] + (n[k] * fv_core::flow::FR) as i64)) }));
        v[0] += 1;
        if odd { v[1] += 1 }
        let bytes = checkpoint::export(&sim);
        match checkpoint::try_import(&bytes) {
            Err(e) => { v[2] += 1; if why.is_empty() { why = format!("tick {}: {e}", sim.world.tick) } }
            Ok(b) => {
                let mut bad = None;
                if b.hash() != sim.hash() { bad = Some("loads as another world") } else if checkpoint::export(&b) != bytes { bad = Some("saves as other bytes") }
                else { beside = Some(b) }
                if let Some(m) = bad { v[3] += 1; if why.is_empty() { why = format!("tick {}: {m}", sim.world.tick) } }
            }
        }
        if (sim.energy_gap(), sim.mass_gap()) != (0, 0) || sim.first_impossible().is_some() { v[3] += 1; if why.is_empty() { why = format!("tick {}: books {} {} {:?}", sim.world.tick, sim.energy_gap(), sim.mass_gap(), sim.first_impossible()) } }
    }
    (v, format!("n {n} split {split} fires {fires} windows {most} shared {} odd {} refused {} differ {}\t{why}", v[0], v[1], v[2], v[3]))
}
