//! Real drops of wood again, now that ground gives by its water: how much
//! less each piece rings on soil and on a lawn than on rock, over 24 throws,
//! and how low a 1.5 kg lump thuds. The lawn is the engine's grass (1.2 % of
//! it solid, two parts water to one of blade) cut to 3 cm [guess].
use fv_core::substance::{table, GRASS, STONE, WOOD};
use fv_sound::ground::{tangle, Ground};
use fv_sound::material::{self, Material};
use fv_sound::modes::{Lump, Ring};
use fv_sound::strike::{Fall, Landing, Strike};
use std::rc::Rc;

fn main() {
    let subs = table();
    let wood = |density: f64| Material { density, ..material::of(WOOD, &subs, 80) };
    let bar = |n: [i32; 2]| -> Vec<Lump> { (0..n[0] * n[1]).map(|i| Lump { at: [i % n[0], i / n[0], 0], fill: 1.0 }).collect() };
    let mut spoon = bar([19, 1]);
    for x in 19..25 { for y in -2..2 { if (x == 19 || x == 24) && (y == -2 || y == 1) { continue } spoon.push(Lump { at: [x, y, 0], fill: 0.45 }) } }
    let throws = |ring: &Rc<Ring>, m: &Material, on: &Ground, speed: f64| -> Vec<Strike> {
        (0..24u64).filter_map(|k| {
            let tilt = 0.01 + 0.02 * k as f64;
            let l = (1.0 + tilt * tilt).sqrt();
            let mut l = Landing::new(ring.clone(), m, on, Fall { up: [tilt / l, 0.0, 1.0 / l], speed, spin: [0.0; 3], grass: false, rattle: true }, k, 3 * k)?;
            l.go(&mut i64::MAX.clone(), f64::INFINITY, &mut |_, _, _, _| {});
            l.tell(0, 0)
        }).collect()
    };
    let rings = |v: &[Strike]| v.iter().flat_map(|s| s.partials.iter().map(|p| p.pj).chain(s.later.iter().flat_map(|h| h.ring.iter().copied()))).sum::<i64>().max(1) as f64;
    let rock = Ground::bare(STONE, material::of(STONE, &subs, 0));
    let lawn = |water| Ground::soil(&subs, water).under(GRASS, tangle(0.03, 0.012, 2_000));
    for (name, cells, h, m) in [
        ("block, 325 g", bar([10, 2]), [0.028, 0.025, 0.03], wood(774.0)),
        ("spoon, 51 g", spoon, [0.0132, 0.013, 0.013], wood(51.0 / 1000.0 / (19.0 + 20.0 * 0.45) / (0.0132 * 0.013 * 0.013))),
    ] {
        let ring = Rc::new(Ring::of_cells(&cells, h, &m).unwrap());
        let hard = throws(&ring, &m, &rock, 4.1);
        println!("{name}: against rock");
        for water in [60, 100, 150, 200, 225, 250, 300] {
            let less = |g: &Ground| { let v = throws(&ring, &m, g, 4.1); (10.0 * (rings(&v) / rings(&hard)).log10(), v.iter().map(|s| s.later.len()).sum::<usize>() as f64 / 24.0) };
            let (a, b) = (less(&Ground::soil(&subs, water)), less(&lawn(water)));
            println!("  soil with {} % water: rings {:.0} dB ({:.1} more blows); a lawn on it {:.0} dB ({:.1})", water / 10, a.0, a.1, b.0, b.1);
        }
    }
    let m = Material { density: 1.5 / (0.1 * 0.1 * 0.17), ..material::of(STONE, &subs, 0) };
    let ring = Rc::new(Ring::of_cells(&[Lump { at: [0; 3], fill: 1.0 }], [0.1, 0.1, 0.17], &m).unwrap());
    println!("a 1.5 kg lump of stone 10 x 10 x 17 cm, dropped 1 m:");
    for water in [100, 150, 200, 225, 250, 300] {
        for (on, g) in [("bare", Ground::soil(&subs, water)), ("lawn", lawn(water))] {
            let v = throws(&ring, &m, &g, 4.43);
            let us = v.iter().map(|s| s.thump.us as i64).sum::<i64>() / v.len().max(1) as i64;
            println!("  soil with {} % water, {on}: touches for {:.1} ms, so the thud is loudest near {} Hz", water / 10, us as f64 / 1e3, 500_000 / us.max(1));
        }
    }
}
