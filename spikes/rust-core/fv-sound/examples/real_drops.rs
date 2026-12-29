//! Two real pieces of wood, at their real size and weight, dropped on the
//! engine's soil and rock with no engine in between (its cells are 10 cm,
//! theirs would be 1): what the knock code says they should sound like.
//! Stiffness is the engine's own unless a second argument gives GPa.
use fv_core::substance::{SOIL, STONE, WOOD};
use fv_core::units::celsius;
use fv_sound::material::{self, Material};
use fv_sound::modes::{Lump, Ring};
use fv_sound::strike::{strike, Fall};

fn main() {
    let subs = fv_core::world::World::new(8, 8, 8, 1, celsius(15)).subs;
    let gpa: Option<f64> = std::env::args().nth(1).and_then(|v| v.parse().ok());
    let wood = |density: f64| -> Material { let mut m = material::of(WOOD, &subs, 80); m.density = density; if let Some(g) = gpa { m.young = g * 1e9 } m };
    let bar = |n: [i32; 3]| -> Vec<Lump> { let mut v = vec![]; for x in 0..n[0] { for y in 0..n[1] { for z in 0..n[2] { v.push(Lump { at: [x, y, z], fill: 1.0 }) } } } v };
    // The spoon: a round 1.5 cm shaft bends like a square one of 1.3 cm; the
    // bowl is 5.2 cm wide and as thick as brings the whole to 51 g.
    let mut spoon = bar([19, 1, 1]);
    for x in 19..25 { for y in -2..2 { if (x == 19 || x == 24) && (y == -2 || y == 1) { continue } spoon.push(Lump { at: [x, y, 0], fill: 0.45 }) } }
    let pieces: [(&str, Vec<Lump>, [f64; 3], Material); 3] = [
        ("block 28 x 5 x 3 cm, 325 g", bar([10, 2, 1]), [0.028, 0.025, 0.03], wood(774.0)),
        ("rod 33 cm, 1.5 cm thick", bar([12, 1, 1]), [0.0275, 0.013, 0.013], wood(700.0)),
        ("spoon 33 cm, 51 g", spoon, [0.0132, 0.013, 0.013], wood(51.0 / 1000.0 / (19.0 + 20.0 * 0.45) / (0.0132 * 0.013 * 0.013))),
    ];
    for (name, cells, h, m) in pieces {
        let ring = Ring::of_cells(&cells, h, &m).unwrap();
        println!("\n{name}: {:.0} g, {:.1} GPa, {:.0} kg/m³", ring.mass * 1000.0, m.young / 1e9, m.density);
        println!("  rings at {:?} Hz", ring.modes.iter().take(12).map(|q| (q.omega / fv_sound::modes::TAU).round() as i64).collect::<Vec<_>>());
        for (ground, id, grass) in [("rock", STONE, false), ("soil", SOIL, false), ("grass", SOIL, true)] {
            for (how, tilt) in [("one end first", 0.03), ("flat", 0.0)] {
                let l = (1.0f64 + tilt * tilt).sqrt();
                let fall = Fall { up: [tilt / l, 0.0, 1.0 / l], speed: 4.1, spin: [0.0; 3], grass, rattle: true };
                let Some(s) = strike(&ring, &m, &material::of(id, &subs, 0), fall, 11, 7) else { println!("  {ground}, {how}: never reaches the soil"); continue };
                println!("  {ground}, {how}: {} more blows, ms after the first: {:?}", s.later.len(), s.later.iter().map(|h| h.after_us / 1000).collect::<Vec<_>>());
                let total: f64 = s.partials.iter().map(|p| p.pj as f64).sum();
                let above: f64 = s.partials.iter().filter(|p| p.dhz > 5000).map(|p| p.pj as f64).sum();
                let centre: f64 = s.partials.iter().map(|p| p.pj as f64 * p.dhz as f64 / 10.0).sum::<f64>() / total;
                let mut by = s.partials.clone();
                by.sort_by_key(|p| -p.pj);
                println!("  {ground}, {how}: contact {} µs, centre {centre:.0} Hz, ringing over 500 Hz {:.1} dB re 1 pJ, click {:.1}, thump {:.1}; loudest {:?} (Hz, dB, fade 60 dB in ms)", s.contact_us, 10.0 * above.max(1.0).log10(),
                    10.0 * (s.click.pj.max(1) as f64).log10(), 10.0 * (s.thump.pj.max(1) as f64).log10(),
                    by.iter().take(5).map(|p| (p.dhz / 10, (10.0 * (p.pj as f64 / by[0].pj as f64).log10()).round() as i64, 13_816 / p.rate)).collect::<Vec<_>>());
            }
        }
    }
}
