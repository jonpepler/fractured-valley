//! How much warmer than the air a bed of dead leaves gets in the sun.
use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::*, units::*, world::World};

/// Byram & Jemison 1943 (Solar radiation and forest fuel moisture,
/// J. Agric. Res. 67:149–176, table 1) shone a lamp as strong as the sun
/// straight down on a bed of dry hardwood leaves in a room and measured the
/// air just under its topmost leaves against the room's. At 1.01 cal/cm² a
/// minute (704 W/m²) in still air: 37 and 42 °F warmer (20.6 and 23.3 °C).
/// Here, once steady (4 minutes; it is no warmer after 6).
///
/// **Known gap (filed 27 December 2026):** 16 °C, about a quarter too cool,
/// and 14 °C for a bed half as heavy. In wind it is near what they measured:
/// at 2.1 mph (0.94 m/s) 12 °C, or 8 for the lighter bed, where their fit
/// gives 9.8; at 5.9 mph (2.6 m/s) and 885 W/m² 10 °C, or 6, where it gives
/// 6.2. So still air carries heat off the bed too fast. Don't tune it to fit.
#[test]
#[should_panic(expected = "a sunlit bed of leaves in still air")]
fn a_sunlit_bed_of_leaves_is_as_warm_as_measured() {
    let t = celsius(27);
    let mut w = World::new(32, 16, 24, 5, t);
    let subs = w.subs.clone();
    for y in 0..w.ny { for x in 0..w.nx {
        for z in 0..2 { w.set(x, y, z, Cell::solid_of(SOIL, 1_000, 100, t, &subs)) }
        w.set(x, y, 2, Cell::solid_of(LEAVES, 1_000, 70, t, &subs));
    }}
    let mut s = Sim::new(w, Sky { sun_w_m2: 704, sun_dir: [0, 0, -65_536], sky_w_m2: 0, clear: false, ..Sky::NIGHT });
    s.flow.wind_mean = [0, 0];
    for _ in 0..4_800 { s.step() }
    let (mut sum, mut n) = (0.0, 0);
    for _ in 0..200 {
        s.step();
        for y in 4..12 { for x in 12..24 { sum += s.world.get(x, y, 2).gas_temperature().celsius_f64() - 27.0; n += 1 } }
    }
    assert_eq!(s.energy_gap(), 0);
    let above = sum / n as f64;
    eprintln!("the air among sunlit leaves: {above:.1} °C above the room's");
    assert!((20.6..=23.3).contains(&above), "a sunlit bed of leaves in still air: {above:.1} °C above the room, measured 20.6 and 23.3");
}
