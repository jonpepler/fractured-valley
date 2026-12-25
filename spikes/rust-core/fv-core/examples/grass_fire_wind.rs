//! How fast a line of fire runs through dry grass in wind: a lawn 12.8 m
//! long and WIDE cells across, 200 g/m² by default, 10 cm tall and at
//! 8 % moisture, lit along its windward end.
//!
//! cargo run --release -p fv-core --example grass_fire_wind -- [WIND mm/s] [WIDE cells] [FILL ‰ of 500 g/m²]
//!
//! Prints how fast the front runs along the middle and at the quarters
//! across, m/min. To judge it by, at 1, 2 and 4 m/s here:
//!
//! - measured, 14–20, 28–40 and 56–78: Cheney, Gould & Catchpole 1993, Int. J.
//!   Wildland Fire 3:31–44, figure 8, cut grass, fires lit along 34–75 m. One
//!   treatment was nearly this bed (11 cm, 225 g/m², 7.6 %). Their wind is at
//!   2 m; this box blows one speed at every height, so it is what the flame
//!   feels: 1.2 to 1.7 times slower, over 10 cm grass, for flames 2 to 0.5 m
//!   tall [U]. They had 1.9 m/s and more, so the first is outside their data;
//! - Rothermel 1972, for this bed: 2.4, 8.3 and 33;
//! - ours on 25 December 2026, 4.8 m wide: 25, 42–45 and 63–71 (1.6 m wide:
//!   18 and 30 at the first two).
use fv_core::{cell::Cell, rad::Sky, sim::{Command, Scheduled, Sim}, substance::*, units::*, world::World};

fn main() {
    let a: Vec<i64> = std::env::args().skip(1).map(|v| v.parse().expect("a whole number")).collect();
    let arg = |k: usize, d: i64| a.get(k).copied().unwrap_or(d);
    let (wind, ny, fill) = (arg(0, 2_000), arg(1, 48) as usize, arg(2, 400));
    let (nx, nz) = (128, 32);
    let t = celsius(20);
    let mut w = World::new(nx, ny, nz, 11, t);
    let subs = w.subs.clone();
    for y in 0..ny { for x in 0..nx {
        for z in 0..2 { w.set(x, y, z, Cell::solid_of(SOIL, 1_000, 100, t, &subs)) }
        w.set(x, y, 2, Cell::solid_of(GRASS, fill, 80, t, &subs));
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    let mut s = Sim::new(w, Sky::afternoon());
    s.flow.wind_mean = [wind, 0];
    for _ in 0..200 { s.step() }
    let start = s.world.tick;
    let mut seq = 0;
    for t in 0..60 { for y in 0..ny { for x in 6..8 {
        seq += 1;
        s.schedule(Scheduled { tick: start + t, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: 2, energy: joules(400) } })
    }}}
    // The front has reached a cell once a tenth of its grass has burnt.
    let rows = [ny / 4, ny / 2, ny * 3 / 4];
    let full: Vec<Vec<i64>> = rows.iter().map(|&y| (0..nx).map(|x| s.world.get(x, y, 2).solid_mass().0).collect()).collect();
    let mut at = vec![vec![0u64; nx]; rows.len()];
    for t in 1..=6_000u64 {
        s.step();
        for (r, &y) in rows.iter().enumerate() { for x in 0..nx {
            if at[r][x] == 0 && s.world.get(x, y, 2).solid_mass().0 < full[r][x] * 9 / 10 { at[r][x] = t }
        }}
        if at.iter().all(|r| r[115] > 0) { break }
    }
    println!("wind {wind} mm/s, {:.1} m wide, {} g/m²", ny as f64 / 10.0, fill / 2);
    for (r, &y) in rows.iter().enumerate() {
        let v = &at[r];
        let speed = |p: usize, q: usize| if v[p] > 0 && v[q] > v[p] { (q - p) as f64 * 0.1 / ((v[q] - v[p]) as f64 * 0.05) * 60.0 } else { 0.0 };
        println!("  {:.1} m across: {:.1} m/min from 2 to 11.5 m ({:.1} in the first half, {:.1} in the second)", y as f64 / 10.0, speed(20, 115), speed(20, 67), speed(67, 115));
    }
    println!("  books: energy gap {}, mass gap {}", s.energy_gap(), s.mass_gap());
}
