//! Steps a saved simulation (`dead_fuel`'s `SAVE_AT`) one tick at a time and
//! reports each window flow's fastest face, largest pressure and where it is,
//! to find where a flow goes wrong.
//!   cargo run --release -p fv-wasm --example replay_fire -- fire.fvsave 20
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let bytes = std::fs::read(&a[0]).expect("a saved simulation");
    let ticks: usize = a.get(1).and_then(|v| v.parse().ok()).unwrap_or(20);
    let mut sim = fv_core::checkpoint::import(&bytes);
    // `REPLAY_SPLIT`: the levels' window split setting from here on (0: one window).
    if let Some(v) = std::env::var("REPLAY_SPLIT").ok().and_then(|v| v.parse().ok()) { sim.levels.as_mut().unwrap().p.split = v }
    { let (cn, half, tenth, least) = emptied(sim.levels.as_ref().unwrap()); println!("as saved, tick {}: coarse cells {cn}; under 50 % of their background's air {half}, under 10 % {tenth}; the emptiest {least:.2} %", sim.world.tick); }
    let fr = fv_core::flow::FR as i64;
    for _ in 0..ticks {
        // `REPLAY_SAVE_AT=tick`: save the simulation there (to `REPLAY_SAVE_FILE`) and stop.
        if std::env::var("REPLAY_SAVE_AT").ok().and_then(|v| v.parse::<u64>().ok()) == Some(sim.world.tick) {
            std::fs::write(std::env::var("REPLAY_SAVE_FILE").unwrap_or("replay.fvsave".into()), fv_core::checkpoint::export(&sim)).unwrap();
            return;
        }
        sim.step();
        let flows: Vec<&fv_core::flow::Flow> = std::iter::once(&sim.flow).chain(sim.flow.edge.iter().flat_map(|e| e.others.iter())).collect();
        let lv = sim.levels.as_ref().unwrap();
        let rss = std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmRSS")).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())).unwrap_or(0) / 1024;
        let hwm = std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmHWM")).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())).unwrap_or(0) / 1024;
        let fine = sim.world.index.keys.iter().filter(|k| !lv.is_coarse_key(**k)).count();
        println!("tick {}: {} windows {:?}; hash {:#018x}; {fine} refined bricks of {}; resident {rss} MB, peak {hwm} MB; books {} {}", sim.world.tick, lv.windows.len(), lv.windows, sim.hash(), sim.world.bricks(), sim.energy_gap(), sim.mass_gap());
        for (fi, f) in flows.iter().enumerate() {
            let o = f.edge.as_ref().map_or([0; 3], |e| e.origin);
            let at = |b: usize| [o[0] + (b % f.cx) as i64 * fr, o[1] + (b / f.cx % f.cy) as i64 * fr, o[2] + (b / (f.cx * f.cy)) as i64 * fr];
            let (pb, p) = f.pressure.iter().enumerate().map(|(b, p)| (b, p.abs())).max_by_key(|t| t.1).unwrap_or((0, 0));
            let (vb, v) = f.vel.iter().enumerate().map(|(b, v)| (b, v.iter().map(|x| x.abs()).max().unwrap())).max_by_key(|t| t.1).unwrap_or((0, 0));
            let fast = f.vel.iter().filter(|v| v.iter().any(|x| x.abs() >= 5_000)).count();
            let clamped = f.vel.iter().filter(|v| v.iter().any(|x| x.abs() as i64 >= fv_core::flow::MAX_SPEED)).count();
            let mass = |c: [i64; 3]| sim.world.try_idx(c[0] as usize, c[1] as usize, c[2] as usize).map(|i| (sim.world.cells[i].gas_mass().0, sim.world.cells[i].energy.0));
            println!("  flow {fi}: {}x{}x{} at {o:?}; |p| max {p} at {:?} (gas, energy {:?}); |v| max {v} at {:?} {:?}; blocks over 5 m/s {fast}, at the clamp {clamped}",
                f.cx, f.cy, f.cz, at(pb), mass(at(pb)), at(vb), f.vel.get(vb));
        }
        // `REPLAY_DUMP=tick`: the cells round the onset spot as the windows see them.
        if std::env::var("REPLAY_DUMP").ok().and_then(|v| v.parse::<u64>().ok()) == Some(sim.world.tick) {
            for z in 158..168 { for y in 366..372 { for x in 140..146 {
                let c = lv.window_cell(&sim.world, x, y, z);
                println!("  cell [{x},{y},{z}] held {} sub {} gas {} µg energy {} µJ T {} mK room {} mL kept? coarse key {}", sim.world.try_idx(x, y, z).is_some(), c.substance, c.gas_mass().0, c.energy.0, c.gas_temperature().0, c.gas_volume_ml(&sim.world.subs), lv.is_coarse_key([(x / 8) as i32, (y / 8) as i32, (z / 8) as i32]));
            } } }
        }
        // The coarse cell over the onset spot (gases…, energy), with its register and dc
        // (none when the levels hold no coarse cell there, as for the default spot in a small scene).
        { let p: Vec<usize> = std::env::var("REPLAY_AT").unwrap_or("140,368,160".into()).split(',').map(|v| v.parse().unwrap()).collect();
          let r = fv_core::levels::R;
          match lv.cidx_opt(p[0] / r, p[1] / r, p[2] / r) { None => println!("  coarse cell at {p:?}: no coarse cell there (set REPLAY_AT)"), Some(cc) => println!("  coarse cell {cc} at {p:?}: fields {:?} register {:?} dc {:?} coarse brick? {}", lv.coarse[cc], lv.register[cc], lv.dc[cc], lv.is_coarse_key([(p[0] / 8) as i32, (p[1] / 8) as i32, (p[2] / 8) as i32])) } }
        println!("  first impossible: {:?}", sim.first_impossible().map(|i| format!("{i:?}").chars().take(160).collect::<String>()));
        // Cells whose gas is colder than absolute zero (energy short of the vapour's latent heat), and the emptiest gas.
        {
            let subs = &sim.world.subs;
            let neg: Vec<usize> = (0..sim.world.cells.len()).filter(|&i| { let c = &sim.world.cells[i]; c.gas_volume_ml(subs) > 0 && c.gas_mass().0 > 0 && c.gas_temperature().0 < 0 }).collect();
            let thin = sim.world.cells.iter().filter(|c| c.gas_volume_ml(subs) >= 1000 && c.gas_mass().0 < 100_000).count();
            let at = |i: usize| { let (ox, oy, oz) = sim.world.brick_origin(i / 512); let l = i % 512; [ox + l % 8, oy + l / 8 % 8, oz + l / 64] };
            println!("  gas below 0 K in {} cells{}; open cells under 0.1 g/L: {thin}", neg.len(), neg.first().map_or(String::new(), |&i| { let c = &sim.world.cells[i]; format!(" (first {:?}: gas {:?} µg, energy {} µJ)", at(i), c.gas.map(|m| m.0), c.energy.0) }));
        }
        // The heaviest gas cell in the world.
        if let Some((i, c)) = sim.world.cells.iter().enumerate().max_by_key(|(_, c)| c.gas_mass().0) {
            let b = i / 512; let (ox, oy, oz) = sim.world.brick_origin(b); let l = i % 512;
            println!("  heaviest gas cell {:?}: {} µg, energy {} µJ", [ox + l % 8, oy + l / 8 % 8, oz + l / 64], c.gas_mass().0, c.energy.0);
        }
    }
}

/// Coarse cells uncovered, and those holding under 50 % and under 10 % of
/// their background's air (a generated world), with the emptiest.
pub fn emptied(lv: &fv_core::levels::Levels) -> (usize, usize, usize, f64) {
    let Some(g) = lv.gen.as_ref() else { return (0, 0, 0, 0.0) };
    let gases = fv_core::substance::GASES;
    let (mut n, mut half, mut tenth, mut least) = (0, 0, 0, f64::MAX);
    for c in 0..lv.coarse.len() {
        if lv.covered(c) { continue }
        let bg: i64 = g.bg[c][..gases].iter().sum();
        if bg <= 0 { continue }
        let now: i64 = lv.coarse[c][..gases].iter().sum();
        let r = now as f64 / bg as f64;
        n += 1;
        if r < 0.5 { half += 1 }
        if r < 0.1 { tenth += 1 }
        least = least.min(r);
    }
    (n, half, tenth, least * 100.0)
}
