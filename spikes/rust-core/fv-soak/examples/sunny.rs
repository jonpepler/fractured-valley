//! Does the sun alone ever make a generated valley's bricks fine (10 cm)?
//! `cargo run --release -p fv-soak --example sunny -- METRES SEED SIM_MINUTES SUN_W_M2 [WIND_MM_S] [SECONDS] [SUBSTANCE [GROW_DAYS]]`
//! Nothing is lit; the sun is held at that strength, 60° up. SUBSTANCE: lay
//! one 40 cm slab of it on the ground first (an untouched valley keeps no
//! cells, so the sun warms nothing in it). Prints ten times: fine bricks,
//! how often a brick was asked for and why (levels.rs WHY_ bits), and the
//! hottest surface of each substance. Stops after SECONDS of real time
//! (default 100).
use fv_soak::*;
fn main() {
    let a: Vec<i64> = std::env::args().skip(1).map(|v| v.parse().unwrap()).collect();
    let (metres, seed, minutes, sun) = (a[0], a[1], a[2], a[3]);
    let wind = a.get(4).copied().unwrap_or(0);
    let cap = a.get(5).copied().unwrap_or(100) as u64;
    let mut place = a.get(6).map_or(String::new(), |s| format!("put lo20 lo12 0 4x4x1 solid:{s} 15\n"));
    if let Some(d) = a.get(7) { place += &format!("grow {d}\n") }
    let sc = Scenario::parse(&format!("fv-soak 1\nscene valley {metres} {seed}\n{}wind {wind} 0\nstep {}\n", place, minutes * 1200)).unwrap();
    let t0 = std::time::Instant::now();
    let mut asked = std::collections::BTreeMap::<u8, usize>::new();
    let (mut most, mut bricks, mut print_at) = (0, 0, 0);
    watch(&sc, |s, tick| {
        { let k = &mut s.sim_mut().sky; k.sun_w_m2 = sun; k.sun_dir = [16_384, 28_378, -56_756]; }
        let sim = s.sim();
        let Some(l) = sim.levels.as_deref() else { return };
        let fine = l.is_coarse.len() - l.coarse_bricks();
        most = most.max(fine);
        if tick % 20 == 0 { for (_, w) in &l.why { *asked.entry(*w as u8).or_default() += 1 } }
        let stop = t0.elapsed().as_secs() >= cap;
        bricks = bricks.max(sim.world.bricks());
        if tick >= print_at || stop {
            print_at = tick + (minutes as u64 * 120).min(if tick < 1200 { 400 } else { 2400 });
            let w = &sim.world;
            let mut hot = [i64::MIN; 16];
            for c in w.cells.iter() { if c.substance != 0 { let t = c.surface_temperature(&w.subs).0; let h = &mut hot[c.substance as usize]; *h = (*h).max(t) } }
            let hot: Vec<String> = hot.iter().enumerate().filter(|(_, t)| **t > i64::MIN).map(|(s, t)| format!("sub{s} {:.1}", *t as f64 / 1000.0 - 273.15)).collect();
            println!("{:.1} min ({} s): fine now {fine}, most {most}, resident bricks at most {bricks}; tag reasons {asked:?}; hottest surfaces °C {hot:?}", tick as f64 / 1200.0, t0.elapsed().as_secs());
        }
        if stop { std::process::exit(0) }
    });
}
