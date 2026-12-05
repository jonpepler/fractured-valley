//! A gas burner like McCaffrey's (1979): wood gas let into a 0.3 m square at
//! ground level on dry stone, in still air. Centreline temperature against
//! McCaffrey, flame height against Heskestad, and where the heat goes.
//!     cargo run --release -p fv-core --example burner -- [kW_net] [ticks]
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::Gas;
use fv_core::transport::FaceVelocity;
use fv_core::units::*;

/// Net heat of combustion of our wood gas: its gross 16 MJ/kg less the
/// latent heat of the water it makes (CH₁.₆O₀.₇ + 1.05 O₂ → CO₂ + 0.8 H₂O:
/// 0.58 kg of water per kg, 1.31 MJ), as burner heat release is booked.
const NET_MJ_PER_KG: f64 = 16.0 - 0.58 * 2.257;

fn mccaffrey(z: f64, q: f64, t0: f64) -> f64 {
    let s = z / q.powf(0.4);
    let (k, eta) = if s < 0.08 { (6.8, 0.5) } else if s < 0.2 { (1.9, 0.0) } else { (1.1, -1.0 / 3.0) };
    (k / 0.9f64).powi(2) * s.powf(2.0 * eta - 1.0) * t0 / (2.0 * 9.81)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let kw: f64 = args.first().and_then(|v| v.parse().ok()).unwrap_or(50.0);
    let ticks: u64 = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(700);
    let (w, cells) = fv_core::scene::burner(32, 32);
    let base = cells[0].2;
    let mut sim = Sim::new(w, Sky::NIGHT);
    sim.flow.wind_mean = [0, 0];
    sim.flames = Some(Vec::new());
    // fuel per cell per tick, µg
    let per = (kw * 1e3 / (NET_MJ_PER_KG * 1e6) * 0.05 * 1e9 / cells.len() as f64).round() as i64;
    let mut seq = 0;
    for t in 0..ticks { for &(x, y, z) in &cells {
        seq += 1;
        sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Gas { x: x as u16, y: y as u16, z: z as u16, mass: Mass(per) } });
        if t < 40 { seq += 1; sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(200) } }) }
    }}
    let (cx, cy) = (cells[4].0, cells[4].1);
    let nz = sim.world.nz;
    let warm = 200u64;
    let (mut temps, mut temps9, mut tops, mut heat_z, mut up) = (vec![0.0f64; nz], vec![0.0f64; nz], Vec::new(), vec![0.0f64; nz], vec![0.0f64; nz]);
    let mut released = 0.0f64;
    let (mut light, mut soot_out) = (0.0f64, 0.0f64);
    let soot_out0 = std::cell::Cell::new(None::<f64>);
    let last = 0i128;
    let mut plume1m = 0.0f64;
    // Gas flowing up out of the burner's own cells and the ring around them,
    // at the top of each of the first layers (kg/s), and its oxygen.
    let mut rise = vec![[0.0f64; 2]; 8];
    // Bottom two layers, burner's 3x3 core and the ring around it (to 5x5):
    // up mass flow, sideways advected inflow into the core, mean temperature.
    let mut split = [[0.0f64; 5]; 2];
    for tick in 1..=ticks {
        sim.step();
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.world.first_impossible(), None);
        // chemical released: chemical that went away, counting what came in by command
        let w = &sim.world;
        let fuel_in = sim.books.commands_mass as f64 * 16.0; // µg × MJ/kg = µJ
        let chem = sim.totals().chemical as f64 - sim.books.edge_chemical() as f64 - fuel_in;
        let _ = (chem, last);
        if tick > warm {
            light += sim.flames.as_ref().unwrap().iter().sum::<i64>() as f64;
            released += (per * cells.len() as i64 * 16_000) as f64; // µg × 16 000 µJ/µg, gross (all of it burns)
            soot_out += sim.books.edge_gas[Gas::Soot as usize] as f64;
        }
        if std::env::var("DBG").is_ok() && (tick % 50 == 0 || (tick > 195 && tick < 240)) {
            let fl = sim.flames.as_ref().unwrap();
            let fuel_box: i64 = w.cells.iter().map(|c| c.gas[Gas::Fuel as usize].0).sum();
            let c = w.get(cx, cy, base);
            let hot = w.cells.iter().filter(|c| c.gas_volume_ml(&w.subs) > 0 && c.gas_temperature() >= fv_core::chem::IGNITION).count();
            let reach = fv_core::chem::flame_reach(w);
            let lit = reach.iter().filter(|&&l| l > 0).count();
            let mut hist = std::collections::BTreeMap::new();
            for &r in reach.iter().filter(|&&l| l > 0) { *hist.entry(r).or_insert(0) += 1 }
            print!("hot {hot} lit {lit} eddies mm:cells {hist:?} ");
            println!("tick {tick}: in {:.2} g, in box {:.2} g, edge fuel {:.2} g, flames {:.1} kW, centre cell {:.0} °C fuel {} O2 {}", sim.books.commands_mass as f64 * 1e-6, fuel_box as f64 * 1e-6, sim.books.edge_gas[Gas::Fuel as usize] as f64 * 1e-6, fl.iter().sum::<i64>() as f64 / 0.35 * 1e-6 * 20.0 / 1e3, c.gas_temperature().celsius_f64(), c.gas[Gas::Fuel as usize].0, c.gas[Gas::Oxygen as usize].0);
        }
        if tick <= warm { continue }
        let fl = sim.flames.as_ref().unwrap();
        let mut top = base;
        for z in base..nz {
            let mut t9 = 0.0;
            for dy in 0..3 { for dx in 0..3 {
                let (x, y) = (cx + dx - 1, cy + dy - 1);
                let i = w.idx(x, y, z);
                t9 += w.cells[i].gas_temperature().celsius_f64() / 9.0;
            }}
            for y in cy - 3..cy + 4 { for x in cx - 3..cx + 4 {
                let i = w.idx(x, y, z);
                heat_z[z] += fl[i] as f64 * 1e-6;
                if fl[i] as f64 > 2.4e6 || w.cells[i].gas_temperature().celsius_f64() > 600.0 { top = top.max(z + 1) }
            }}
            temps[z] += w.get(cx, cy, z).gas_temperature().celsius_f64();
            temps9[z] += t9;
            up[z] += sim.flow.face(cx as i64, cy as i64, z as i64, 2) as f64 / 1000.0;
        }
        tops.push((top - base) as f64 * 0.1);
        for k in 0..8 { let z = base + k; for y in cy - 2..cy + 3 { for x in cx - 2..cx + 3 {
            let u = sim.flow.face(x as i64, y as i64, z as i64, 2) as f64 / 1000.0;
            let d = if u > 0.0 { w.get(x, y, z) } else { w.get(x, y, z + 1) };
            let ml = d.gas_volume_ml(&w.subs) as f64; if ml <= 0.0 { continue }
            let per = u * 0.01 / (ml * 1e-6) * 1e-9; // µg in cell → kg/s
            rise[k][0] += d.gas_mass().0 as f64 * per; rise[k][1] += d.gas[Gas::Oxygen as usize].0 as f64 * per;
        }}}
        for k in 0..2 { let z = base + k;
            let dens = |c: &fv_core::cell::Cell| { let ml = c.gas_volume_ml(&w.subs) as f64; if ml <= 0.0 { 0.0 } else { c.gas_mass().0 as f64 / ml * 1e-3 } }; // kg/m³
            for y in cy - 2..cy + 3 { for x in cx - 2..cx + 3 {
                let core = x + 1 >= cx && x <= cx + 1 && y + 1 >= cy && y <= cy + 1;
                let u = sim.flow.face(x as i64, y as i64, z as i64, 2) as f64 / 1000.0;
                let d = if u > 0.0 { w.get(x, y, z) } else { w.get(x, y, z + 1) };
                let m = dens(d) * u * 0.01;
                if core { split[k][0] += m; split[k][2] += w.get(x, y, z).gas_temperature().celsius_f64() / 9.0 } else { split[k][1] += m; split[k][3] += w.get(x, y, z).gas_temperature().celsius_f64() / 16.0 }
            }}
            // advected inflow across the core's four sides
            for j in 0..3 { let a = cx - 1 + j; let b = cy - 1 + j;
                for (fx, fy, axis, sign) in [(cx - 2, b, 0usize, 1.0), (cx + 1, b, 0, -1.0), (a, cy - 2, 1, 1.0), (a, cy + 1, 1, -1.0)] {
                    let u = sim.flow.face(fx as i64, fy as i64, z as i64, axis) as f64 / 1000.0 * sign;
                    let (ox, oy) = if axis == 0 { (fx + 1, fy) } else { (fx, fy + 1) };
                    let d = if u * sign > 0.0 { w.get(fx, fy, z) } else { w.get(ox, oy, z) };
                    split[k][4] += dens(d) * u * 0.01;
                }}
        }
        // sensible heat up through 1 m (top of layer base+9)
        let z = base + 9;
        for y in 0..w.ny { for x in 0..w.nx {
            let u = sim.flow.face(x as i64, y as i64, z as i64, 2) as f64 / 1000.0;
            let d = if u > 0.0 { w.get(x, y, z) } else { w.get(x, y, z + 1) };
            let ml = d.gas_volume_ml(&w.subs) as f64;
            if ml <= 0.0 { continue }
            let excess = (d.energy.0 - d.latent().0 - (d.gas_capacity() * w.ambient).0) as f64 * 1e-6;
            plume1m += excess * u * 0.01 / (ml * 1e-6) / 1e3;
        }}
    }
    let n = (ticks - warm) as f64;
    let _ = soot_out0;
    let soot_in_box: f64 = sim.world.cells.iter().map(|c| c.gas[Gas::Soot as usize].0 as f64).sum();
    println!("flame light {:.1} kW: radiant fraction {:.3} of gross heat (cellulosic flames 0.20–0.28); soot in the box at the end {:.2} g, out of the box so far {:.2} g, against {:.1} g of fuel ({:.2} %; wood ~1.5 %)",
        light / n * 20.0 * 1e-9, light / released, soot_in_box * 1e-6, -sim.books.edge_gas[Gas::Soot as usize] as f64 * 1e-6, sim.books.commands_mass as f64 * 1e-6,
        100.0 * (soot_in_box - sim.books.edge_gas[Gas::Soot as usize] as f64) / sim.books.commands_mass as f64);
    // Heat the flames released (their light is 35 % of it), gross.
    let q_gross = released * 1e-6 / (n * 0.05) / 1e3;
    let q_net = q_gross * NET_MJ_PER_KG / 16.0;
    tops.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let flame = tops[tops.len() / 2];
    let d = 0.3;
    let hesk = 0.235 * q_net.powf(0.4) - 1.02 * d;
    let total: f64 = heat_z.iter().sum();
    println!("burner {kw:.0} kW asked: released {q_gross:.1} kW gross, {q_net:.1} kW net; plume sensible heat through 1 m {:.1} kW ({:.0} % of net)", plume1m / n, 100.0 * plume1m / n / q_net);
    println!("flame height {flame:.2} m, Heskestad {hesk:.2} m; flame light by height: {}", heat_z.iter().enumerate().filter(|(_, v)| **v / total.max(1e-9) > 0.01).map(|(z, v)| format!("{:.1}m:{:.2}", (z - base) as f64 * 0.1, v / total)).collect::<Vec<_>>().join(" "));
    for k in 0..8 { println!("  up through {:.1} m (5x5 cells): gas {:.3} kg/s, O2 {:.4} kg/s", (k + 1) as f64 * 0.1, rise[k][0] / n, rise[k][1] / n) }
    for k in 0..2 { let s = split[k]; println!("  layer {k}: up through top, core {:.4} ring {:.4} kg/s; advected in through core sides {:.4} kg/s; mean T core {:.0} ring {:.0} °C", s[0] / n, s[1] / n, s[4] / n, s[2] / n, s[3] / n) }
    println!("height m | centre °C rise | 3x3 mean rise | McCaffrey rise | up m/s");
    let t0 = 15.0;
    for z in base..(base + 16).min(nz) {
        let h = (z - base) as f64 * 0.1 + 0.05;
        println!("  {h:4.2} | {:6.0} | {:6.0} | {:6.0} | {:5.2}", temps[z] / n - t0, temps9[z] / n - t0, mccaffrey(h, q_net, t0 + 273.15), up[z] / n);
    }
}
