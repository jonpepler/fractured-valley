//! What burns far downwind of a grass fire: the 25.6 m strip of fv-core's
//! `row4_at_scale_long_strip`, all at 10 cm. Every second it prints the bricks
//! `Levels::fire_bricks` would call on fire more than 4 bricks ahead of the
//! burning grass, by reason, with an example cell.
//!
//! cargo run --release -p fv-soak --example far_flames [-- SECONDS]
use fv_core::cell::{Cell, CHAR, VOLATILE};
use fv_core::levels::Tags;
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;
fn main() {
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(34);
    let (nx, ny, nz) = (256usize, 16usize, 16usize);
    let mut sim = Sim::new(World::new(nx, ny, nz, 3, celsius(15)), Sky::NIGHT);
    sim.flow.wind_mean = [1_000, 0];
    let subs = sim.world.subs.clone();
    let grass = Cell::solid_of(GRASS, 1000, 100, celsius(15), &subs);
    for y in 0..ny { for x in 0..nx { sim.world.set(x, y, 0, grass) } }
    sim.books = fv_core::ledger::Books::open(&sim.world);
    let mut seq = 0;
    for t in 0..100 { for y in 0..ny { for x in 2..4 {
        seq += 1;
        sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: 0, energy: joules(400) } });
    }}}
    let full = sim.world.get(10, 8, 0).solid[VOLATILE].0;
    let hot = Tags::default().hot_solid;
    for t in 1..=secs * 20 {
        sim.step();
        if t % 20 != 0 { continue }
        let mut front = 0;
        for y in 0..ny { for x in 0..nx { if sim.world.get(x, y, 0).solid[VOLATILE].0 < full * 9 / 10 { front = front.max(x) } } }
        let (mut most_fuel, mut hottest, mut glowing, mut n, mut over) = (0, 0, 0, 0, 0);
        let mut far = std::collections::BTreeMap::<usize, Vec<String>>::new();
        for z in 0..nz { for y in 0..ny { for x in 0..nx {
            let c = sim.world.get(x, y, z);
            let fuel = c.solid[VOLATILE].0 + c.solid[CHAR].0;
            let glows = fuel > 0 && (c.surface_temperature(&subs) >= hot || c.solid_temperature(&subs) >= hot);
            if x / 8 > front / 8 + 4 && (c.lit || glows) {
                n += 1; glowing += glows as i32;
                let g = c.gas[Gas::Fuel as usize].0;
                over += (g > 100) as i32; most_fuel = most_fuel.max(g); hottest = hottest.max(c.gas_temperature().0 / 1000 - 273);
                far.entry(x / 8).or_default().push(format!("({x},{y},{z}) {}{} gas {} C, surface {} C, solid {:?}, gases {:?}",
                    if c.lit { "lit " } else { "" }, if glows { "glows" } else { "" }, c.gas_temperature().0 / 1000 - 273,
                    c.surface_temperature(&subs).0 / 1000 - 273, c.solid.map(|m| m.0), c.gas.map(|m| m.0)));
            }
        }}}
        println!("t {:>2} s: grass burnt to brick {}; beyond +4: {n} cells ({glowing} glowing fuel, {over} with over 100 µg of fuel gas), most fuel gas {most_fuel} µg, hottest air {hottest} C{}", t / 20, front / 8,
            far.iter().map(|(b, v)| format!("\n   brick {b}: {} cells, e.g. {}", v.len(), v[0])).collect::<String>());
    }
}
