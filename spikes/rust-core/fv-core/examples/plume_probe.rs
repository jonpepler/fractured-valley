//! Like-for-like plume probe: the still-air campfire (the plume test's
//! setup) or McCaffrey's gas burner, measured the same way.
//!
//!     cargo run --release -p fv-core --example plume_probe -- campfire
//!     cargo run --release -p fv-core --example plume_probe -- burner [kW_net]
//!
//! Env (campfire only): GRASS (per-mille moisture of the ground's grass,
//! default 900; `stone` lays a stone floor instead), FUEL (moisture of wood
//! and kindling, per mille, default as the scene: 100 / 80).
//! Env: TICKS (700), WARM (200: ticks before the averaging window).
//!
//! Prints: gross heat release (chemical energy gone) and net (less the
//! latent heat of the water combustion made), where along the height it was
//! released (chemical energy gone per layer in the reaction phase), the heat
//! partition, the plume's sensible and latent heat through planes, and the
//! centreline against McCaffrey in z/Q^0.4 bins, from the bed's bottom and
//! from its top. Books checked every tick.
use std::sync::{Arc, Mutex};
use fv_core::cell::{Cell, VOLATILE, CHAR};
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::transport::FaceVelocity;
use fv_core::units::*;

const NET_MJ_PER_KG: f64 = 16.0 - 0.58 * 2.257;

fn mccaffrey(z: f64, q: f64, t0: f64) -> f64 {
    let s = z / q.powf(0.4);
    let (k, eta) = if s < 0.08 { (6.8, 0.5) } else if s < 0.2 { (1.9, 0.0) } else { (1.1, -1.0 / 3.0) };
    (k / 0.9f64).powi(2) * s.powf(2.0 * eta - 1.0) * t0 / (2.0 * 9.81)
}
fn env(k: &str) -> Option<String> { std::env::var(k).ok() }

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().cloned().unwrap_or_else(|| "campfire".into());
    let ticks: u64 = env("TICKS").and_then(|v| v.parse().ok()).unwrap_or(700);
    let warm: u64 = env("WARM").and_then(|v| v.parse().ok()).unwrap_or(200);
    let (n, nz) = (32usize, 32usize);
    let base = 4usize;
    let burner = mode == "burner";
    let mut seq = 0;
    let mut queue = Vec::new();
    // centre columns (x, y) to average for the centreline; footprint box
    let (world, centre, foot, bed_top) = if burner {
        let kw: f64 = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(50.0);
        let (w, cells) = fv_core::scene::burner(n, nz);
        let per = (kw * 1e3 / (NET_MJ_PER_KG * 1e6) * 0.05 * 1e9 / cells.len() as f64).round() as i64;
        for t in 0..ticks { for &(x, y, z) in &cells {
            seq += 1;
            queue.push(Scheduled { tick: t, peer: 0, seq, command: Command::Gas { x: x as u16, y: y as u16, z: z as u16, mass: Mass(per) } });
            if t < 40 { seq += 1; queue.push(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(200) } }) }
        }}
        let (cx, cy) = (cells[4].0, cells[4].1);
        (w, vec![(cx, cy)], (cx - 1, cy - 1, 3usize), base)
    } else {
        let s = fv_core::scene::campfire(n, nz);
        let mut w = s.world;
        let subs = w.subs.clone();
        let t = celsius(15);
        let grass = env("GRASS").unwrap_or_else(|| "900".into());
        let fuel: Option<i64> = env("FUEL").and_then(|v| v.parse().ok());
        for z in 0..nz { for y in 0..n { for x in 0..n {
            let c = *w.get(x, y, z);
            let new = match c.substance {
                GRASS if grass == "stone" => Some(Cell::solid_of(STONE, 1000, 2, t, &subs)),
                GRASS => Some(Cell::solid_of(GRASS, 1000, grass.parse().unwrap(), t, &subs)),
                WOOD | KINDLING if fuel.is_some() => Some(Cell::solid_of(c.substance, 1000, fuel.unwrap(), t, &subs)),
                _ => None,
            };
            if let Some(c) = new { w.set(x, y, z, c) }
        }}}
        fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
        for tick in 0..200u64 { for &(x, y, z) in &s.torch {
            queue.push(Scheduled { tick, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(500) } });
            seq += 1;
        }}
        let (cx, cy, size) = s.fire;
        (w, vec![(cx + 1, cy + 1), (cx + 2, cy + 1), (cx + 1, cy + 2), (cx + 2, cy + 2)], (cx, cy, size), base + 3)
    };
    let mut sim = Sim::new(world, Sky::NIGHT);
    sim.flow.wind_mean = [0, 0];
    sim.flames = Some(Vec::new());
    for s in queue { sim.schedule(s) }
    // Heat released by layer in the reaction phase (chemical energy gone), µJ.
    let by_z = Arc::new(Mutex::new(vec![0.0f64; nz]));
    // heat released over the fire's footprint columns vs outside them, µJ
    let by_xy = Arc::new(Mutex::new([0.0f64; 2]));
    let fp = foot;
    let on = Arc::new(Mutex::new(false));
    {
        let (by_z, on, by_xy) = (by_z.clone(), on.clone(), by_xy.clone());
        sim.react_hook = Some(Box::new(move |w, flow| {
            let inside = |x: usize, y: usize| x >= fp.0 && x < fp.0 + fp.2 && y >= fp.1 && y < fp.1 + fp.2;
            let chem = |w: &fv_core::world::World| { let mut v = vec![0i128; nz + 2]; for z in 0..nz { for y in 0..w.ny { for x in 0..w.nx { let e = w.get(x, y, z).chemical(&w.subs).0 as i128; v[z] += e; v[nz + (!inside(x, y)) as usize] += e } } } v };
            let measure = *on.lock().unwrap();
            let before = if measure { chem(w) } else { Vec::new() };
            fv_core::chem::react_in(w, flow);
            if measure { let after = chem(w); let mut b = by_z.lock().unwrap(); for z in 0..nz { b[z] += (before[z] - after[z]) as f64 } let mut o = by_xy.lock().unwrap(); for k in 0..2 { o[k] += (before[nz + k] - after[nz + k]) as f64 } }
        }));
    }
    let amb = sim.world.ambient;
    // [gas sensible, fuel solids, grass, ground (stone, soil), other] J
    let stores = |sim: &Sim| -> [f64; 5] {
        let mut o = [0.0; 5];
        for c in &sim.world.cells {
            o[0] += (c.energy.0 - c.latent().0 - (c.gas_capacity() * amb).0) as f64 * 1e-6;
            let k = match c.substance { KINDLING | WOOD => 1, GRASS => 2, STONE | SOIL => 3, _ => 4 };
            o[k] += (c.solid_energy.0 + c.skin.0) as f64 * 1e-6;
        }
        o
    };
    // All water ever (liquid, vapour, drops, counting what left), µg.
    let water = |sim: &Sim| -> i128 {
        let t = sim.totals();
        t.water_mass + t.gas_mass[Gas::Vapour as usize] + t.gas_mass[Gas::Droplets as usize] - sim.books.edge_gas[Gas::Vapour as usize] - sim.books.edge_gas[Gas::Droplets as usize]
    };
    // Water that came out of solids (grass, fuel), µg: liquid water held in cells gone.
    let liquid = |sim: &Sim| -> i128 { sim.totals().water_mass };
    let chem = |sim: &Sim| -> i128 {
        let fed = if burner { sim.books.commands_mass * 16_000 } else { 0 };
        sim.totals().chemical - sim.books.edge_chemical() - fed
    };
    // solid chemical energy in grass and in the fuel bed, µJ
    let solid_chem = |sim: &Sim| -> [i128; 2] { let mut o = [0i128; 2]; for c in &sim.world.cells { let s = &sim.world.subs[c.substance as usize]; let e = (c.solid[VOLATILE] * s.volatile_chemical + c.solid[CHAR] * CHAR_CHEMICAL).0 as i128; match c.substance { GRASS => o[0] += e, WOOD | KINDLING => o[1] += e, _ => {} } } o };
    let mut sc0 = [0i128; 2];
    let planes = [5usize, 10, 15]; // tops of layers base+k-1: 0.5, 1.0, 1.5 m above the base
    let (mut sens, mut lat) = ([0.0f64; 3], [0.0f64; 3]);
    let mut temps = vec![0.0f64; nz];
    // per layer: time-mean of the hottest gas within ±6 cells of the centre, and the
    // ΔT-weighted centroid's offset from the centre (x, y, cells)
    let (mut hottest, mut cen) = (vec![0.0f64; nz], vec![[0.0f64; 2]; nz]);
    let mut alt = vec![0.0f64; nz]; // burner: a 2x2 average off its centre cell, as the campfire samples
    let mid = (centre.iter().map(|c| c.0 as f64).sum::<f64>() / centre.len() as f64, centre.iter().map(|c| c.1 as f64).sum::<f64>() / centre.len() as f64);
    let mut light = 0.0f64;
    let (mut c0, mut w0, mut l0, mut r0, mut e0, mut s0) = (0i128, 0i128, 0i128, 0i128, 0i128, [0.0; 5]);
    let mut q_by_window = Vec::new();
    let mut last = 0i128;
    for tick in 1..=ticks {
        sim.step();
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.mass_gap(), 0);
        assert_eq!(sim.world.first_impossible(), None);
        if tick % 50 == 0 { let c = chem(&sim); if tick > 50 { q_by_window.push((tick, (last - c) as f64 * 1e-6 / 2.5 / 1e3)) } last = c; }
        if tick == warm {
            sc0 = solid_chem(&sim); c0 = chem(&sim); w0 = water(&sim); l0 = liquid(&sim);
            r0 = sim.books.radiation_out - sim.books.radiation_in; e0 = sim.books.edge_energy; s0 = stores(&sim);
            *on.lock().unwrap() = true;
        }
        if tick <= warm { continue }
        let w = &sim.world;
        light += sim.flames.as_ref().unwrap().iter().sum::<i64>() as f64 * 1e-6;
        for z in base..nz {
            for &(x, y) in &centre { temps[z] += w.get(x, y, z).gas_temperature().celsius_f64() / centre.len() as f64 }
            let (mx, my) = (mid.0 as usize, mid.1 as usize);
            for (x, y) in [(mx, my), (mx + 1, my), (mx, my + 1), (mx + 1, my + 1)] { alt[z] += w.get(x, y, z).gas_temperature().celsius_f64() / 4.0 }
            let (mut m, mut sw, mut sx, mut sy) = (0.0f64, 0.0, 0.0, 0.0);
            for y in mid.1 as usize - 6..mid.1 as usize + 8 { for x in mid.0 as usize - 6..mid.0 as usize + 8 {
                let c = w.get(x, y, z);
                if c.gas_volume_ml(&w.subs) <= 0 { continue }
                let dt = c.gas_temperature().celsius_f64() - 15.0;
                m = m.max(dt);
                let wt = dt.max(0.0).powi(2);
                sw += wt; sx += wt * (x as f64 - mid.0); sy += wt * (y as f64 - mid.1);
            }}
            hottest[z] += m;
            if sw > 0.0 { cen[z][0] += sx / sw; cen[z][1] += sy / sw }
        }
        for (k, &p) in planes.iter().enumerate() {
            let z = base + p - 1;
            for y in 0..w.ny { for x in 0..w.nx {
                let u = sim.flow.face(x as i64, y as i64, z as i64, 2) as f64 / 1000.0;
                let d = if u > 0.0 { w.get(x, y, z) } else { w.get(x, y, z + 1) };
                let ml = d.gas_volume_ml(&w.subs) as f64;
                if ml <= 0.0 { continue }
                let f = u * 0.01 / (ml * 1e-6); // share of the donor crossing per second
                sens[k] += (d.energy.0 - d.latent().0 - (d.gas_capacity() * w.ambient).0) as f64 * 1e-6 * f;
                lat[k] += d.latent().0 as f64 * 1e-6 * f;
            }}
        }
    }
    let k = (ticks - warm) as f64;
    let secs = k * 0.05;
    let gross = (c0 - chem(&sim)) as f64 * 1e-6 / secs / 1e3;
    let made_water = (water(&sim) - w0) as f64 * 1e-9; // kg
    let freed_water = (l0 - liquid(&sim)) as f64 * 1e-9; // kg out of solids
    let net = gross - made_water * 2257.0 / secs;
    let rad = ((sim.books.radiation_out - sim.books.radiation_in) - r0) as f64 * 1e-6 / secs / 1e3;
    let edge = -((sim.books.edge_energy - e0) as f64) * 1e-6 / secs / 1e3;
    let st = stores(&sim);
    let d: Vec<f64> = (0..5).map(|i| (st[i] - s0[i]) / secs / 1e3).collect();
    println!("== {mode} {} ticks {warm}..{ticks} ({secs:.0} s) GRASS={:?} FUEL={:?}", if burner { args.get(1).cloned().unwrap_or("50".into()) } else { String::new() }, env("GRASS"), env("FUEL"));
    println!("Q gross {gross:.1} kW, product water {:.1} g/s (latent {:.1} kW), net {net:.1} kW; water out of solids {:.1} g/s (latent {:.1} kW)", made_water / secs * 1e3, made_water * 2257.0 / secs, freed_water / secs * 1e3, freed_water * 2257.0 / secs);
    println!("Q gross per 2.5 s: {}", q_by_window.iter().map(|(t, q)| format!("{t}:{q:.0}")).collect::<Vec<_>>().join(" "));
    println!("flame light {:.1} kW ({:.0} % of gross)", light / secs / 1e3, 100.0 * light / secs / 1e3 / gross);
    println!("partition (kW, % of gross): radiation out {rad:.1} ({:.0}), edges {edge:.1} ({:.0}), gas sensible stored {:.1} ({:.0}), fuel {:.1} ({:.0}), grass {:.1} ({:.0}), ground {:.1} ({:.0})",
        100.0 * rad / gross, 100.0 * edge / gross, d[0], 100.0 * d[0] / gross, d[1], 100.0 * d[1] / gross, d[2], 100.0 * d[2] / gross, d[3], 100.0 * d[3] / gross);
    for (i, &p) in planes.iter().enumerate() {
        println!("  through {:.1} m above base: sensible {:.1} kW ({:.0} % gross, {:.0} % net), latent {:.1} kW", p as f64 * 0.1, sens[i] / k / 1e3, 100.0 * sens[i] / k / 1e3 / gross, 100.0 * sens[i] / k / 1e3 / net, lat[i] / k / 1e3);
    }
    let bz = by_z.lock().unwrap();
    let tot: f64 = bz.iter().sum();
    println!("heat released by layer above base (share): {}", (0..nz).filter(|&z| bz[z].abs() / tot > 0.005).map(|z| format!("{:.1}:{:.2}", (z as f64 - base as f64) * 0.1, bz[z] / tot)).collect::<Vec<_>>().join(" "));
    let xy = by_xy.lock().unwrap();
    let sc = solid_chem(&sim);
    println!("  released over the footprint columns {:.0} %, outside {:.0} %; solid chemical energy used: grass {:.1} kW, fuel bed {:.1} kW", 100.0 * xy[0] / tot, 100.0 * xy[1] / tot, (sc0[0] - sc[0]) as f64 * 1e-6 / secs / 1e3, (sc0[1] - sc[1]) as f64 * 1e-6 / secs / 1e3);
    println!("  (in-react total {:.1} kW)", tot * 1e-6 / secs / 1e3);
    let _ = foot;
    let t0 = 288.15;
    for (label, q) in [("gross", gross), ("net", net)] {
        for (from, z0) in [("bed bottom", base), ("bed top", bed_top)] {
            let mut bins = [(0.0f64, 0.0f64, 0usize); 2];
            let mut rows = String::new();
            for z in z0..nz {
                let h = (z - z0) as f64 * 0.1 + 0.05;
                let s = h / q.powf(0.4);
                let got = temps[z] / k - 15.0;
                let want = mccaffrey(h, q, t0);
                let b = if (0.08..0.2).contains(&s) { 0 } else if (0.2..=0.3).contains(&s) { 1 } else { continue };
                bins[b].0 += got / want; bins[b].1 += (got / want).ln(); bins[b].2 += 1;
                rows += &format!(" {h:.2}:{got:.0}/{want:.0}");
            }
            println!("Q {label} {q:.1} kW, heights from {from}: ratio sim/McCaffrey flame-flicker(0.08-0.2) {:.2} [{} cells], plume(0.2-0.3) {:.2} [{} cells] |{rows}",
                (bins[0].1 / bins[0].2.max(1) as f64).exp(), bins[0].2, (bins[1].1 / bins[1].2.max(1) as f64).exp(), bins[1].2);
        }
    }
    println!("centreline rise by height above base (K): {}", (base..(base + 16).min(nz)).map(|z| format!("{:.2}:{:.0}", (z - base) as f64 * 0.1 + 0.05, temps[z] / k - 15.0)).collect::<Vec<_>>().join(" "));
    println!("hottest in layer, mean rise K (centroid offset x,y cells): {}", (base..(base + 16).min(nz)).map(|z| format!("{:.2}:{:.0}({:+.1},{:+.1})", (z - base) as f64 * 0.1 + 0.05, hottest[z] / k, cen[z][0] / k, cen[z][1] / k)).collect::<Vec<_>>().join(" "));
    if burner { println!("burner 2x2 off-centre sample rise K: {}", (base..(base + 16).min(nz)).map(|z| format!("{:.2}:{:.0}", (z - base) as f64 * 0.1 + 0.05, alt[z] / k - 15.0)).collect::<Vec<_>>().join(" ")) }
    println!("books: energy gap {}, mass gap {}, impossible {:?}", sim.energy_gap(), sim.mass_gap(), sim.world.first_impossible());
}
