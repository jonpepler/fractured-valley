//! Living grass's stomata against a published transpiration rate.
//!
//! The scene is a lawn 12.8 m long downwind and 1.6 m wide, five cells of
//! soil under one cell of grass at 40 % of a full cell (200 g/m², a leaf area
//! index of 4), alive (water 1 200 ‰ of its dry mass, the substance's
//! `typical_moisture`, fv-plants' `LIVE_MOISTURE`), at 18 °C under
//! `Sky::afternoon()` in a 2 m/s wind, read 9.6 to 12 m from its windward
//! edge. The plants' sap flow is stood in for by topping each grass cell's
//! water back up to that line every second. What that puts back is what the
//! grass gave off: its transpiration.
//!
//! **Why so long.** Until 25 December 2026 it was an 0.8 m patch, and dry air
//! from outside blew straight through it: from the grass's air to the air
//! above, vapour met 11 s/m at 0.5 m/s, where FAO-56 has 416 for a wide field
//! (208/u₂). Ten metres in it meets 143, and 66 to 79 at 2 m/s, where FAO-56
//! has 104. It still falls a little there, 2 to 3 % every 2 m; on a 25.6 m
//! lawn another 12 m of grass takes off 1.5 % (6.65 to 6.55 mm, the meadow's
//! own leaves).
//!
//! The yardstick is FAO-56's reference evapotranspiration ET₀ for clipped,
//! well-watered grass (Allen, Pereira, Raes & Smith 1998, Crop
//! evapotranspiration, FAO Irrigation and Drainage Paper 56): the hourly
//! Penman–Monteith form, eq. 53, worked out below from the scene's own
//! sunlight, air temperature, humidity and wind. Its leaves let out 10 mm/s
//! (r_l = 100 s/m, eq. 5), so for this test ours do too; the valley's meadow
//! has its own, lower figure (`GRASS_STOMATA`).
//!
//! Tolerance, fixed on 22 December 2026 before any result: within ±30 % of
//! ET₀. FAO-56's hourly ET₀ is itself good to about ±10–15 % against
//! lysimeters, and the scene is not quite FAO's reference surface (a leaf area
//! index of 4, not 2.9; the engine's grass albedo, not 0.23; a sun that
//! stands still). Nothing is fitted to this test any more.

use fv_core::cell::Cell;
use fv_core::rad::{daylight_w_m2, Sky};
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

/// Cells to 10 cm: the scenes are as big whatever a cell's size.
const F: usize = 100 / CELL_MM as usize;
const N: usize = 8 * F;
/// The long lawn: its length downwind, its width, and where it is read (along,
/// and across: its middle, clear of the open sides).
const LONG: usize = 128 * F;
const WIDE: usize = 16 * F;
const READ: std::ops::Range<usize> = 96 * F..120 * F;
const MIDDLE: std::ops::Range<usize> = 6 * F..10 * F;
/// Its wind, mm/s.
const WIND: i64 = 2_000;
const GRASS_Z: usize = 5 * F;
/// Sap refill: the grass is topped back up every this many ticks (1 s).
const REFILL_TICKS: u64 = 20;
const TICKS_PER_MIN: u64 = 60 * 20;

fn world(free_surface: bool) -> World { lawn(N, N, 12 * F, free_surface) }
fn lawn(nx: usize, ny: usize, nz: usize, free_surface: bool) -> World {
    let mut w = World::new(nx, ny, nz, 11, celsius(18));
    if free_surface { w.subs[GRASS as usize].stomata = Stomata::NONE }
    let subs = w.subs.clone();
    let t = celsius(18);
    for y in 0..ny { for x in 0..nx {
        for z in 0..GRASS_Z { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 200, t, &subs)) }
        // Grass at 40 % of a full cell, alive.
        for z in GRASS_Z..GRASS_Z + F { w.set(x, y, z, Cell { living: true, ..Cell::solid_of(GRASS, 400, 1_200, t, &subs) }) }
    }}
    w
}

/// Tops every grass cell's water back up to its living line, each store
/// kept at its temperature. Returns the water added, µg.
fn refill(sim: &mut Sim) -> i64 { let ny = sim.world.ny; refill_along(sim, 0..ny).iter().sum() }
/// [`refill`], as added at each x, counting only the cells at `across` it.
fn refill_along(sim: &mut Sim, across: std::ops::Range<usize>) -> Vec<i64> {
    let subs = sim.world.subs.clone();
    let mut added = vec![0; sim.world.nx];
    for y in 0..sim.world.ny { for x in 0..sim.world.nx { for z in GRASS_Z..GRASS_Z + F {
        let c = *sim.world.get(x, y, z);
        let line = c.solid_mass().0 * subs[GRASS as usize].typical_moisture / 1_000;
        if c.water.0 >= line { continue }
        let (ts, tc) = (c.surface_temperature(&subs), c.solid_temperature(&subs));
        let mut n = c;
        n.water = Mass(line);
        n.skin = n.skin_capacity(&subs) * ts;
        n.solid_energy = n.core_capacity(&subs) * tc;
        if across.contains(&y) { added[x] += line - c.water.0 }
        sim.world.set(x, y, z, n);
    }}}
    added
}

fn grass_water(sim: &Sim) -> i64 {
    (0..N * N * F).map(|i| sim.world.get(i % N, i / N % N, GRASS_Z + i / (N * N)).water.0).sum()
}

/// The grass's transpiration over `minutes` after `warm` minutes of warm-up,
/// mm of water a day over the patch.
fn transpiration_mm_day(free_surface: bool, warm: u64, minutes: u64) -> f64 {
    let mut sim = Sim::new(world(free_surface), Sky::afternoon());
    let mut tick = 0u64;
    let mut run = |sim: &mut Sim, ticks: u64| -> i64 {
        let mut added = 0;
        for _ in 0..ticks {
            sim.step();
            tick += 1;
            if tick % REFILL_TICKS == 0 { added += refill(sim) }
        }
        added
    };
    run(&mut sim, warm * TICKS_PER_MIN);
    let before = grass_water(&sim);
    let added = run(&mut sim, minutes * TICKS_PER_MIN);
    let lost_ug = added + before - grass_water(&sim);
    let subs = &sim.world.subs;
    let warm_mk: i64 = (0..N * N).map(|i| { let c = sim.world.get(i % N, i / N, GRASS_Z); (c.surface_temperature(subs) - sim.world.outside_air.gas_temperature()).0 }).sum::<i64>() / (N * N) as i64;
    eprintln!("(stomata {}: the blades {:.2} K above the air outside)", !free_surface, warm_mk as f64 / 1_000.0);
    // µg over the patch's area → mm of water (1 mm on 1 m² is 1 kg).
    let area_m2 = (N * N) as f64 * (CELL_MM as f64 / 1_000.0).powi(2);
    let mm = lost_ug as f64 * 1e-9 / area_m2;
    mm * (24.0 * 60.0) / minutes as f64
}

/// FAO-56 hourly reference ET₀ (eq. 53), mm/h, for the scene's sky and the
/// air around it. Every step is FAO-56's, by equation number.
fn fao56_et0_mm_h(sky: &Sky, air: &Cell, subs: &[Substance], wind_m_s: f64) -> f64 {
    let t_c = (air.gas_temperature().0 as f64) / 1_000.0 - 273.15;
    // Actual vapour pressure from the air's own vapour: e = ρ_v·R_v·T.
    let ml = air.gas_volume_ml(subs) as f64;
    let rho_v = air.gas[Gas::Vapour as usize].0 as f64 * 1e-9 / (ml * 1e-6); // kg/m³
    let ea = rho_v * 461.5 * (t_c + 273.15) / 1_000.0; // kPa
    let es = 0.6108 * (17.27 * t_c / (t_c + 237.3)).exp(); // eq. 11
    let delta = 4_098.0 * es / (t_c + 237.3).powi(2); // eq. 13
    let gamma = 0.665e-3 * 101.3; // eq. 8, sea level
    // Radiation, W/m²: the sky's sunlight and skylight on level ground.
    let rs = daylight_w_m2(sky) as f64;
    let rns = (1.0 - 0.23) * rs; // eq. 38, the reference albedo
    // Net longwave, eq. 39: a clear sky, so R_s/R_so = 1.
    let sigma = 5.670e-8;
    let rnl = sigma * (t_c + 273.15).powi(4) * (0.34 - 0.14 * ea.sqrt()) * (1.35 * 1.0 - 0.35);
    let rn = rns - rnl; // eq. 40
    let g = 0.1 * rn; // eq. 45, daylight hours
    let mj_h = (rn - g) * 3_600.0 / 1e6;
    // FAO-56 (ch. 3, wind speed) puts a floor of 0.5 m/s under u₂: below it,
    // the air the surface's own heat stirs carries vapour anyway.
    let u2 = wind_m_s.max(0.5);
    (0.408 * delta * mj_h + gamma * 37.0 / (t_c + 273.15) * u2 * (es - ea)) / (delta + gamma * (1.0 + 0.34 * u2))
}

/// FAO-56's own leaves: 10 mm/s per one-sided area, 100 mm/s·m² a kilogram at
/// 20 m²/kg over the sunlit half, spread over the blades' whole surface.
fn fao56_leaves(subs: &[Substance]) -> Stomata {
    let g = &subs[GRASS as usize];
    let m2_per_kg = g.surface_per_volume as f64 * (1.0 - g.porosity.0 as f64 / (1u64 << 32) as f64) * (CELL_MM as f64 / 1_000.0).powi(3) / (g.full_mass.0 as f64 * 1e-9);
    let light = (100.0 / m2_per_kg * 1_000.0).round() as i64;
    Stomata { light_um_s: light, dark_um_s: light / 10 }
}

/// (31 December 2026: +14 % of ET₀, 8.45 against 7.44 mm a day; +6 % before
/// the sky's light came in at a box's sides too.)
#[test]
fn living_grass_transpires_at_the_fao56_reference_rate() {
    let mut w = lawn(LONG, WIDE, 16 * F, false);
    w.subs[GRASS as usize].stomata = fao56_leaves(&w.subs);
    let et0 = fao56_et0_mm_h(&Sky::afternoon(), &w.outside_air, &w.subs, WIND as f64 / 1e3) * 24.0;
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.flow.wind_mean = [WIND, 0];
    // A minute for the wind to cross it, then 40 s read.
    let (warm, run) = (1_200, 800);
    // Water put back every 2 m along, to show the windward edge drying faster.
    let mut put = vec![0i64; LONG];
    for t in 1..=warm + run {
        sim.step();
        if t % REFILL_TICKS == 0 { for (p, a) in put.iter_mut().zip(refill_along(&mut sim, MIDDLE)) { if t > warm { *p += a } } }
    }
    let added: i64 = put[READ].iter().sum();
    let area_m2 = (READ.len() * MIDDLE.len()) as f64 * (CELL_MM as f64 / 1_000.0).powi(2);
    let live = added as f64 * 1e-9 / area_m2 * (86_400.0 / (run as f64 * 0.05));
    let mm = |a: usize| put[(a - 10) * F..(a + 10) * F].iter().sum::<i64>() as f64 * 1e-9 / ((20 * F * MIDDLE.len()) as f64 * (CELL_MM as f64 / 1_000.0).powi(2)) * (86_400.0 / (run as f64 * 0.05));
    eprintln!("a long lawn 1 m either side of 2, 4, 6, 8 and 10 m in: {:.2?} mm/day", [20, 40, 60, 80, 100].map(mm));
    eprintln!("ET0 {et0:.2} mm/day, a long lawn {live:.2} mm/day ({:+.0} %)", (live / et0 - 1.0) * 100.0);
    assert!((5.0..10.0).contains(&et0), "the scene's ET0 is a summer afternoon's: {et0:.2} mm/day");
    assert!((live / et0 - 1.0).abs() <= 0.30, "a long lawn {live:.2} mm/day against ET0 {et0:.2}");
}

/// A watch, not a check against anything measured: the meadow's own leaves on
/// the 0.8 m patch gave 7.74 mm a day on 25 December 2026. A change here means
/// the engine now moves water off grass differently: find out why, then set it
/// again. (From 24 December it read 40 % more, for a day unnoticed: blades had
/// been counted at 63 % of their surface till then.) From 29 December 2026
/// it reads 8.13, 5 % more: the patch's box takes the sky's light through
/// its sides too, as open ground beside it would let in (the lighter dusk the
/// owner approved on 31 December).
#[test]
fn a_small_patch_of_meadow_gives_off_what_it_did() {
    let live = transpiration_mm_day(false, 10, 60);
    eprintln!("an 0.8 m patch of meadow: {live:.2} mm/day");
    assert!((7.72..=8.54).contains(&live), "an 0.8 m patch of meadow gives off {live:.2} mm/day, not about 8.13");
}

/// The same patch with the grass's stomata taken out (a free wet surface,
/// as before this change) gives off far more than ET₀: what the stomata fix.
#[test]
fn without_stomata_the_same_grass_gives_off_far_more() {
    let w = world(true);
    let et0 = fao56_et0_mm_h(&Sky::afternoon(), &w.outside_air, &w.subs, 0.5) * 24.0;
    let free = transpiration_mm_day(true, 10, 20);
    eprintln!("ET0 {et0:.2} mm/day, free wet surface {free:.2} mm/day");
    assert!(free > 1.5 * et0, "a free wet surface {free:.2} mm/day against ET0 {et0:.2}");
}

/// The stomata's light response: shut in the dark, nearly open in the
/// afternoon sun, and nothing for matter without stomata.
#[test]
fn stomata_follow_the_daylight() {
    use fv_core::chem::stomatal_um_s;
    let g = GRASS_STOMATA;
    assert_eq!(stomatal_um_s(g, daylight_w_m2(&Sky::NIGHT)), g.dark_um_s);
    assert_eq!(stomatal_um_s(g, daylight_w_m2(&Sky::moon())), g.dark_um_s);
    let noon = stomatal_um_s(g, 1_000);
    assert_eq!(noon, g.light_um_s);
    let pm = stomatal_um_s(g, daylight_w_m2(&Sky::afternoon()));
    assert!(pm > g.dark_um_s + (g.light_um_s - g.dark_um_s) * 9 / 10 && pm < noon, "{pm}");
    for s in fv_core::substance::table() {
        if s.name != "grass" && s.name != "leaves" { assert_eq!(stomatal_um_s(s.stomata, 1_000), 0, "{}", s.name) }
    }
}

/// Stomata hold back a living leaf's own water only: cured grass, and rain
/// or dew lying on living grass, dry exactly as they did before, bit for
/// bit, by day and by night.
#[test]
fn cured_grass_and_water_on_the_blades_dry_as_any_wet_surface() {
    use fv_core::chem::react_cell;
    let w = world(false);
    let subs = w.subs.clone();
    let mut bare = subs.clone();
    bare[GRASS as usize].stomata = Stomata::NONE;
    let t = fv_core::tables::tables();
    let line = subs[GRASS as usize].typical_moisture;
    // (moisture in ‰ of dry mass, whether the stomata should make a
    // difference): cured, cured and damp, living, living in the rain.
    for (moisture, held) in [(80, false), (150, false), (line * 49 / 100, false), (line, true), (line * 3, false)] {
        for daylight in [0, 300, 1_000] {
            let mut c = Cell { living: true, ..Cell::solid_of(GRASS, 400, moisture, celsius(18), &subs) };
            // Dry the air in it, so that it evaporates.
            c.gas[Gas::Vapour as usize].0 /= 2;
            let a = react_cell(c, &subs, t, celsius(18), 0, 0, daylight);
            let b = react_cell(c, &bare, t, celsius(18), 0, 0, daylight);
            assert!(b.water.0 < c.water.0, "{moisture} ‰: a wet surface dries");
            if held { assert!(a.water.0 > b.water.0, "{moisture} ‰, {daylight} W/m²: a living leaf holds its water back") }
            else { assert!(a == b, "{moisture} ‰, {daylight} W/m²: it dries as before: {} and {} µg left", a.water.0, b.water.0) }
            // Dead grass, however wet the rain has left it, holds none back.
            c.living = false;
            assert!(react_cell(c, &subs, t, celsius(18), 0, 0, daylight) == react_cell(c, &bare, t, celsius(18), 0, 0, daylight), "{moisture} ‰: dead grass dries freely");
        }
    }
}
