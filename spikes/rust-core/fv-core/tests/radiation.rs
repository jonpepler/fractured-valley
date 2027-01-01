//! Radiation as one system: heat, light and ionising radiation travel the
//! same way, every packet is counted, and the light a scene is lit by is only
//! what the simulation emitted.

use fv_core::cell::Cell;
use fv_core::rad::{radiate, Light, Sky};
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

fn ground(n: usize, nz: usize, depth: usize) -> World {
    let mut w = World::new(n, n, nz, 9, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 0..depth { for y in 0..n { for x in 0..n { w.set(x, y, z, stone) } } }
    w
}

/// A campfire: a bed of kindling (dry twigs) with a few logs laid over it.
/// Fires start in kindling; a torch can't light a 10 cm log on its own.
fn campfire(w: &mut World, cx: usize, cy: usize, z0: usize) {
    let subs = w.subs.clone();
    let wood = Cell::solid_of(WOOD, 1000, 100, celsius(15), &subs);
    let kindling = Cell::solid_of(KINDLING, 1000, 80, celsius(15), &subs);
    for y in cy..cy + 3 { for x in cx..cx + 3 { w.set(x, y, z0, kindling) } }
    for x in cx..cx + 3 { w.set(x, cy, z0 + 1, wood); w.set(x, cy + 2, z0 + 1, wood) }
}

fn light_torch(sim: &mut Sim, x: u16, y: u16, z: u16, ticks: u64) {
    for t in 0..ticks { sim.schedule(Scheduled { tick: t, peer: 0, seq: (x as u32) << 8 | y as u32, command: Command::Heat { x, y, z, energy: joules(400) } }) }
}

#[test]
fn at_night_a_fire_lights_only_what_is_near_it() {
    let mut w = ground(32, 32, 4);
    campfire(&mut w, 15, 15, 4);
    let mut sim = Sim::new(w, Sky::NIGHT);
    for (x, y) in [(15, 15), (17, 15), (16, 16)] { light_torch(&mut sim, x, y, 4, 100) }
    let mut near = 0i64;
    let mut far = 0i64;
    for _ in 0..800 {
        sim.step();
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.first_impossible(), None, "a store went negative");
        let w = &sim.world;
        let lit = |x: usize, y: usize| { let l = sim.light.incident[w.idx(x, y, 3)]; l[0] + l[1] + l[2] };
        near += lit(13, 15) + lit(19, 16) + lit(16, 13);
        far += lit(1, 1) + lit(30, 30) + lit(1, 30);
    }
    // A clear night sky still sends its heat radiation (infrared, booked as
    // coming in), but no light: what lights the ground is the fire's.
    assert!(sim.books.radiation_in > 0, "the night sky's heat radiation came in");
    assert!(near > 0, "the fire's own light reached the ground beside it");
    assert!(near > 20 * far.max(1), "and much less of it reached far corners ({near} near, {far} far)");
}

#[test]
fn a_wall_beside_a_fire_gets_hot_and_the_heat_soaks_in() {
    let mut w = ground(32, 32, 4);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    // A stone wall one cell thick, 2 m long and 1.2 m high, with a fire 20 cm from it.
    for z in 4..16 { for x in 6..26 { w.set(x, 14, z, stone) } }
    bond_all(&mut w, natural_bonds);
    // A fire built against the wall: two campfires side by side.
    campfire(&mut w, 13, 15, 4);
    campfire(&mut w, 17, 15, 4);
    let mut sim = Sim::new(w, Sky::NIGHT);
    for (x, y) in [(13, 15), (15, 16), (17, 15), (19, 16)] { light_torch(&mut sim, x, y, 4, 100) }
    let hottest = |s: &Sim, f: &dyn Fn(&Cell) -> f64| (14..20).map(|x| f(s.world.get(x, 14, 5))).fold(f64::MIN, f64::max);
    let subs = sim.world.subs.clone();
    let face = |c: &Cell| c.surface_temperature(&subs).celsius_f64();
    let core = |c: &Cell| c.solid_temperature(&subs).celsius_f64();
    let (face0, core0) = (hottest(&sim, &face), hottest(&sim, &core));
    // Two minutes of fire.
    for _ in 0..2400 { sim.step() }
    assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.first_impossible(), None, "a store went negative");
    let (face1, core1) = (hottest(&sim, &face), hottest(&sim, &core));
    // Stone's face (its outer centimetre) heats within minutes; the heat
    // soaks into the rest over tens of minutes (10 cm of stone: L²/α ≈ 40 min).
    assert!(face1 > face0 + 15.0, "the wall's face warmed from {face0:.1} to {face1:.1} °C");
    assert!(core1 > core0 + 0.3, "and heat soaked into it: {core0:.2} → {core1:.2} °C");
}

#[test]
fn a_radioactive_rock_warms_what_is_near_it_and_stone_stops_its_rays() {
    let mut w = ground(32, 32, 8);
    let subs = w.subs.clone();
    let ore = Cell::solid_of(ORE, 1000, 0, celsius(15), &subs);
    for z in 6..9 { for y in 14..17 { for x in 14..17 { w.set(x, y, z, ore) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let t0 = sim.world.get(15, 15, 7).solid_temperature(&sim.world.subs);
    // The decay energy still to come, counted as the books count it (i128): at
    // 10 cm, 27 cells of ore hold 27 × 4.6×10¹⁷ µJ ≈ 1.25×10¹⁹ µJ, past i64::MAX.
    let nuclear0 = fv_core::ledger::Totals::of(&sim.world).nuclear;
    let mut dose_air = 0i64;
    let mut dose_stone_near = 0i64;
    let mut dose_stone_deep = 0i64;
    for _ in 0..600 {
        sim.step();
        assert_eq!(sim.energy_gap(), 0, "decay energy is counted to the microjoule");
        let w = &sim.world;
        dose_air += sim.light.dose[w.idx(15, 15, 11)];
        dose_stone_near += sim.light.dose[w.idx(15, 15, 5)];
        dose_stone_deep += sim.light.dose[w.idx(15, 15, 1)];
    }
    let t1 = sim.world.get(15, 15, 7).solid_temperature(&sim.world.subs);
    let nuclear1 = fv_core::ledger::Totals::of(&sim.world).nuclear;
    assert!(nuclear1 < nuclear0, "it decayed");
    assert!(t1 > t0, "and warmed itself: {:.2} → {:.2} °C", t0.celsius_f64(), t1.celsius_f64());
    assert!(dose_stone_near > 0, "its rays reached the stone just under it");
    assert!(dose_stone_near > 10 * dose_stone_deep.max(1), "stone stops them: {dose_stone_near} µJ 1 cell down, {dose_stone_deep} µJ 5 cells down");
    let _ = dose_air;
}

/// A bed of kindling lit at one point, or all over (the same torch per cell):
/// the centre's peak temperature, and the whole fire's visible light per
/// burning cell, over 30 s.
fn kindling_fire(lit: &[(u16, u16)]) -> (Sim, f64, f64, f64) {
    let (sim, solid, gas, per_cell, _) = kindling_run(lit);
    (sim, solid, gas, per_cell)
}

/// [`kindling_fire`], and also the visible light sent per µJ of flame light
/// the burning gas set (`Sim::flames`: its radiant share of the gas's heat).
fn kindling_run(lit: &[(u16, u16)]) -> (Sim, f64, f64, f64, f64) {
    let mut w = ground(16, 16, 4);
    let subs = w.subs.clone();
    let kindling = Cell::solid_of(KINDLING, 1000, 80, celsius(15), &subs);
    let full = kindling.solid[fv_core::cell::VOLATILE].0;
    for y in 6..11 { for x in 6..11 { w.set(x, y, 4, kindling) } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    sim.flames = Some(Vec::new());
    for &(x, y) in lit { light_torch(&mut sim, x, y, 4, 100) }
    let (mut solid, mut gas, mut glow, mut burning, mut flames) = (0f64, 0f64, 0f64, 0f64, 0f64);
    for _ in 0..600 {
        sim.step();
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.first_impossible(), None, "a store went negative");
        let w = &sim.world;
        let c = w.get(8, 8, 4);
        if w.tick > 150 { solid = solid.max(c.surface_temperature(&w.subs).celsius_f64()) }
        gas = gas.max(c.gas_temperature().celsius_f64());
        if w.tick > 150 {
            // Everything the fire sends out as light, over the twigs alight.
            glow += sim.light.glow.iter().map(|g| g.iter().sum::<i64>()).sum::<i64>() as f64;
            flames += sim.flames.as_ref().unwrap().iter().sum::<i64>() as f64;
            burning += (6..11).flat_map(|y| (6..11).map(move |x| (x, y))).filter(|&(x, y)| w.get(x, y, 4).solid[fv_core::cell::VOLATILE].0 < full * 39 / 40).count() as f64;
        }
    }
    (sim, solid, gas, glow / burning.max(1.0), glow / flames.max(1.0))
}

#[test]
fn a_bigger_fire_burns_hotter() {
    // Nothing sets this: burning twigs surrounded by burning twigs take in
    // each other's heat and light, so lose less and run hotter.
    let (_, small_solid, small_gas, small_glow) = kindling_fire(&[(8, 8)]);
    let all: Vec<(u16, u16)> = (7..10).flat_map(|y| (7..10).map(move |x| (x, y))).collect();
    let (sim, big_solid, big_gas, big_glow) = kindling_fire(&all);
    eprintln!("twigs {small_solid:.0} → {big_solid:.0} °C, gas {small_gas:.0} → {big_gas:.0} °C, glow per cell alight {small_glow:.0} → {big_glow:.0}");
    assert!(big_solid > small_solid + 30.0, "twigs: {small_solid:.0} °C alone, {big_solid:.0} °C in a bigger fire");
    assert!(big_gas > small_gas + 30.0, "gas: {small_gas:.0} °C alone, {big_gas:.0} °C in a bigger fire");
    let _ = (small_glow, big_glow);
    // And the heat stays near the fire: books that balance can still hide
    // energy put in the wrong place, so bound it too.
    let w = &sim.world;
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
        // Sideways, at the bed's height and below: above it is the plume
        // (a ~50 kW fire's flames reach ~0.9 m: Heskestad's flame height),
        // which the scene's 0.5 m/s breeze leans over a few cells.
        let far = x.abs_diff(8).max(y.abs_diff(8)) >= 5 && z <= 4;
        let t = w.get(x, y, z).temperature(&w.subs).celsius_f64();
        if far { assert!(t < 150.0, "{t:.0} °C at ({x}, {y}, {z}), far from the fire") }
    }}}
}

#[test]
fn a_bigger_fire_sends_the_same_light_for_the_gas_it_burns() {
    // A flame radiates a fixed share of the heat its gas releases (0.3:
    // chem's RADIANT_PERMILLE), its own gas and soot glow included, so the
    // visible light the scene sends per joule of that flame light is the
    // same for one twig alight and for nine: within 3 %. It catches light
    // lost or made in a bigger fire. (This replaced "a bigger fire is
    // brighter for the same area alight", 27 Dec 2026. That test claimed a
    // flame's light was its soot glowing for an eddy's turnover, longer in
    // a bigger fire's bigger eddies, so a bigger fire was brighter per cell
    // alight. That was reasoned, never measured, and the rule it rested on
    // is gone; with the fixed share a big fire's middle, short of air, burns
    // and so shines a little less per cell, as the old test found once for
    // a fixed 35 %, research 27 Nov, section 24.)
    let (_, _, _, _, small) = kindling_run(&[(8, 8)]);
    let all: Vec<(u16, u16)> = (7..10).flat_map(|y| (7..10).map(move |x| (x, y))).collect();
    let (_, _, _, _, big) = kindling_run(&all);
    eprintln!("visible light sent per µJ of flame light: {small:.6} alone, {big:.6} in a bigger fire");
    assert!(small > 0.0 && (big / small - 1.0).abs() <= 0.03, "visible light per µJ of flame light: {small:.6} alone, {big:.6} in a bigger fire");
}

#[test]
fn soot_glows_more_in_the_visible_than_a_grey_body() {
    // A grey body at 1 400 K gives ~0.025 % of its emission as visible light;
    // soot (κ_λ ∝ λ^−0.83) ~0.084 % by direct integration of κ_λB_λ. The
    // engine uses each visible band's plain-mean κ (the one packets are
    // absorbed by), which is 2–5 % above the Planck-weighted one at 1 400 K:
    // 0.086 %.
    let t = fv_core::tables::tables();
    let one = fv_core::units::Fraction::ONE.0 as f64;
    let visible = |b: [u64; 4]| (b[1] + b[2] + b[3]) as f64 / one;
    let (grey, soot) = (visible(t.bands[1_400]), visible(t.soot_bands[1_400]));
    eprintln!("visible at 1400 K: grey {grey:.6}, soot {soot:.6}");
    assert!((grey - 0.000254).abs() < 0.00001, "grey {grey}");
    assert!((soot - 0.000856).abs() < 0.00001, "soot {soot}");
    // Every row still adds up to all of it.
    for k in [300, 1_000, 1_400, 3_000, 5_778] { assert_eq!(t.soot_bands[k].iter().sum::<u64>(), fv_core::units::Fraction::ONE.0) }
    // One κ_λ behind it, fixed by the grey 1 per metre per mg/L the engine
    // used before as soot's Planck mean at 1 400 K, rising as T^0.83.
    let planck_mean = |k: usize| t.soot_emission[k].iter().sum::<u64>() as f64 / one;
    eprintln!("soot κ_P: {:.4} at 1400 K, {:.4} at 700 K, {:.4} at 2000 K", planck_mean(1_400), planck_mean(700), planck_mean(2_000));
    assert!((planck_mean(1_400) - 1.0).abs() < 0.002);
    assert!((planck_mean(700) / planck_mean(1_400) - 0.5f64.powf(0.83)).abs() < 0.01);
    // Smoke stops visible light more readily than heat: 3.3–4.5 per metre
    // per mg/L in red to blue.
    let q16 = 65_536.0;
    let vis = t.soot_kappa_vis.map(|k| k as f64 / q16);
    eprintln!("soot κ red/green/blue {vis:.3?}, infrared from a 1400 K source {:.3}", t.soot_kappa_ir[1_400] as f64 / q16);
    assert!(vis[0] > 3.2 && vis[0] < vis[1] && vis[1] < vis[2] && vis[2] < 4.6);
}

/// A sealed 8-cell stone box, walls and air all at `t` (well above ambient),
/// its air holding `soot_ug_per_ml` (= mg/L) of soot.
fn sooty_oven(t: Temperature, soot_ug_per_ml: i64) -> World {
    let mut w = World::new(8, 8, 8, 5, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 0, t, &subs);
    let mut air = Cell::air(t, &subs);
    air.gas[Gas::Soot as usize] = Mass(soot_ug_per_ml * CELL_VOLUME_ML);
    air.set_temperature(t, &subs);
    for z in 0..8 { for y in 0..8 { for x in 0..8 {
        let wall = [x, y, z].iter().any(|&v| v == 0 || v == 7);
        w.set(x, y, z, if wall { stone } else { air });
    }}}
    w
}

/// Kirchhoff in a closed box: matter at one temperature, lit only by itself,
/// neither gains nor loses heat. It must hold band by band, or soot would
/// pump energy between infrared and light. Soot absorbs as κ_λ ∝ λ^−0.83,
/// and so must emit by the same κ_λ: if it emitted by that spectrum but
/// absorbed grey, it would glow ~3× more visible light than it soaks up.
/// Returns each band's net gain to the soot as a share of what it emitted.
fn soot_band_balance(mode: fv_core::rad::Radiation, runs: u64) -> [f64; 4] {
    use fv_core::rad::{radiate_by, Light};
    let t = Temperature(1_500_000);
    let base = sooty_oven(t, 1);
    let interior = |x: usize, y: usize, z: usize| [x, y, z].iter().all(|&v| v != 0 && v != 7);
    let (mut gas_gain, mut vis_in, mut vis_out) = (0i128, [0i128; 3], [0i128; 3]);
    for run in 0..runs {
        let mut w = base.clone();
        w.tick = run;
        let mut light = Light::new(w.cells.len());
        let before: Vec<Cell> = w.cells.clone();
        radiate_by(mode, &mut w, &Sky::NIGHT, &mut light);
        assert_eq!(w.first_impossible(), None);
        // Books: what every cell lost is what left the box (nothing comes in).
        let lost: i128 = before.iter().zip(&w.cells).map(|(a, b)| (a.thermal() - b.thermal()).0 as i128).sum();
        let out: i128 = w.tallies.iter().map(|t| (t.radiation_out - t.radiation_in) as i128).sum();
        assert_eq!(lost, out, "every microjoule booked");
        for z in 0..8 { for y in 0..8 { for x in 0..8 {
            if !interior(x, y, z) { continue }
            let i = w.idx(x, y, z);
            gas_gain += (w.cells[i].energy - before[i].energy).0 as i128;
            for b in 0..3 { vis_in[b] += light.incident[i][b] as i128; vis_out[b] += light.glow[i][b] as i128 }
        }}}
    }
    // The soot's infrared: what its air gained, less the visible part. As
    // the scale to judge it by, its emission at the old grey κ (1 per metre
    // per mg/L, 4κV = 0.004 m² per mg): σ(T⁴ − T_amb⁴) × area × tick.
    let tab = fv_core::tables::tables();
    let net = (tab.sigma_t4[1_500] - tab.sigma_t4[288]) as f64 * 1e-6;
    let soot_mg = (216 * CELL_VOLUME_ML) as f64 / 1_000.0;
    let ir_scale = net * 0.004 * soot_mg * 0.05 * 1e6 * runs as f64; // µJ
    let vis_gain: i128 = (0..3).map(|b| vis_in[b] - vis_out[b]).sum();
    let ir = (gas_gain - vis_gain) as f64 / ir_scale;
    let rel = |b: usize| (vis_in[b] - vis_out[b]) as f64 / vis_out[b].max(1) as f64;
    eprintln!("{mode:?}: net gain / emitted — IR {ir:+.4}, red {:+.4}, green {:+.4}, blue {:+.4} (visible emitted {vis_out:?} µJ)", rel(0), rel(1), rel(2));
    [ir, rel(0), rel(1), rel(2)]
}

#[test]
fn soot_in_a_closed_box_at_one_temperature_neither_gains_nor_loses_in_any_band() {
    use fv_core::rad::Radiation;
    // Packets: Monte Carlo, so the balance holds on average; 24 ticks of
    // ~10⁴ packets each put the noise well under the bounds.
    let p = soot_band_balance(Radiation::Packets, 24);
    for (b, (gain, bound)) in p.iter().zip([0.02, 0.03, 0.03, 0.06]).enumerate() {
        assert!(gain.abs() < bound, "packets, band {b}: soot gains {gain:+.4} of what it emits");
    }
    // The field: no noise, but its fixed directions and truncated bounces
    // leave a small bias.
    let f = soot_band_balance(Radiation::Field, 1);
    for (b, gain) in f.iter().enumerate() {
        assert!(gain.abs() < 0.05, "field, band {b}: soot gains {gain:+.4} of what it emits");
    }
}

/// The same closed box for airy solids: a bed of `sub` across its floor, all
/// at one temperature. Returns the bed's net gain as a share of what a black
/// floor there would send up.
fn bed_balance(sub: u8, change: impl Fn(&mut Substance), runs: u64) -> f64 {
    use fv_core::rad::{radiate, Light};
    let t = Temperature(600_000);
    let mut w = sooty_oven(t, 0);
    change(&mut w.subs[sub as usize]);
    let bed = Cell::solid_of(sub, 1_000, 0, t, &w.subs);
    for y in 1..7 { for x in 1..7 { w.set(x, y, 1, bed) } }
    let heat = |w: &World| -> i128 { (1..7).flat_map(|y| (1..7).map(move |x| (x, y))).map(|(x, y)| w.get(x, y, 1).thermal().0 as i128).sum() };
    let mut gain = 0;
    for run in 0..runs {
        let mut w = w.clone();
        w.tick = run;
        let before = heat(&w);
        let mut light = Light::new(w.cells.len());
        radiate(&mut w, &Sky::NIGHT, &mut light);
        gain += heat(&w) - before;
    }
    // σT⁴ (µW/m²) × 36 faces × 0.01 m² × 0.05 s a tick.
    gain as f64 / (fv_core::tables::tables().sigma_t4[600] as f64 * 36.0 * 0.01 * 0.05 * runs as f64)
}

/// However much surface an airy solid has, it sends as much as it takes in:
/// its emission starts all through the cell, and what the rest of the cell
/// stops of it is absorbed again as any light is. (It was held to a black
/// cube's six faces, so matter with more surface than that warmed itself:
/// moss kept 2.1 times what a black floor sends. 24 Dec.)
///
/// Over 6 000 runs the packets are 2 to 4 % short here, from two small biases
/// of the walk: a packet that bounces off a blade goes on from where it came
/// into the cell, not from the blade (1 to 3 %), and the absorption table is
/// read rounding down (0.7 %). With neither they balance within 0.3 %.
/// Known gap: the field (`Radiation::Field`) still warms beds this dense.
#[test]
fn a_dense_bed_at_one_temperature_neither_gains_nor_loses() {
    let as_is = |_: &mut Substance| {};
    let real_blades = |s: &mut Substance| s.porosity = Fraction(Fraction::ONE.0 / 1_000 * 988);
    let beds: Vec<(&str, f64)> = std::thread::scope(|s| {
        let runs = 2_000; // noise about ±0.01
        let h = [
            ("kindling", s.spawn(move || bed_balance(KINDLING, as_is, runs))),
            ("grass", s.spawn(move || bed_balance(GRASS, as_is, runs))),
            ("grass with 138 m² of surface a m³", s.spawn(move || bed_balance(GRASS, real_blades, runs))),
            ("moss", s.spawn(move || bed_balance(MOSS, as_is, runs))),
        ];
        h.into_iter().map(|(what, h)| (what, h.join().unwrap())).collect()
    });
    for (what, gain) in &beds { eprintln!("{what}: gains {gain:+.4} of what a black floor sends") }
    for (what, gain) in beds { assert!(gain.abs() < 0.08, "{what} gains {gain:+.4} of what a black floor sends") }
}

/// The steady sources (sky, sun, the surroundings through the box's sides)
/// are split into parts by where they enter the box; each tick traces one
/// part afresh and deposits all of them. The first tick has no cache and
/// traces every part; from then on each tick replaces only its own part,
/// and a checkpoint taken mid-round brings back every part exactly.
#[test]
fn the_steady_sources_are_traced_a_part_a_tick_and_resume_exactly_from_a_checkpoint() {
    use fv_core::rad::{steady_part, STEADY_EVERY, STEADY_PARTS};
    let make = || {
        let mut w = ground(16, 16, 4);
        campfire(&mut w, 6, 6, 4);
        let mut sim = Sim::new(w, Sky::afternoon());
        light_torch(&mut sim, 7, 7, 4, 20);
        sim
    };
    // Every face of the box is tiled by all four parts.
    for z in [0, 1] { let mut seen = [false; STEADY_PARTS]; for y in 0..2 { for x in 0..2 { seen[steady_part(x, y, z)] = true } } assert!(seen.iter().all(|&s| s)) }
    let mut sim = make();
    sim.step();
    let st = sim.light.steady.as_deref().expect("the cache").clone();
    assert_eq!(st.traced, [0; STEADY_PARTS], "the first tick traces every part");
    assert!(st.parts.iter().all(|p| p.edge.iter().any(|e| e.0 > 0)), "every part brings light in");
    for t in 1..10u64 {
        let before = sim.light.steady.as_deref().unwrap().clone();
        sim.step();
        let after = sim.light.steady.as_deref().unwrap();
        let k = (t % STEADY_EVERY) as usize;
        for p in 0..STEADY_PARTS {
            if p == k { assert_eq!(after.traced[p], t, "tick {t}: part {p} traced") } else { assert_eq!(after.parts[p], before.parts[p], "tick {t}: part {p} kept") }
        }
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "tick {t}: books");
        assert_eq!(sim.first_impossible(), None);
    }
    // Mid-round (part 2 next), out and back in: the same from then on.
    let mut b = fv_core::checkpoint::import(&fv_core::checkpoint::export(&sim));
    assert_eq!(sim.world.tick % STEADY_EVERY, 2);
    assert_eq!(b.light.steady, sim.light.steady);
    for t in 0..9 {
        sim.step();
        b.step();
        assert_eq!(sim.hash(), b.hash(), "tick {t} after the checkpoint");
    }
}

/// The parts are traced brick by brick on the thread pool, with deposits as
/// integer sums: one thread or several give the same bits on every tick,
/// over the first tick (every part at once) and two rounds of the parts.
#[test]
fn the_steady_parts_give_the_same_bits_on_any_number_of_threads() {
    let run = |threads: usize| rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("pool").install(|| {
        let mut w = ground(16, 8, 4);
        campfire(&mut w, 6, 6, 4);
        let mut sim = Sim::new(w, Sky::afternoon());
        light_torch(&mut sim, 7, 7, 4, 20);
        (0..10).map(|_| { sim.step(); (sim.hash(), sim.light.steady.as_deref().expect("the cache").clone()) }).collect::<Vec<_>>()
    });
    let base = run(4);
    for threads in [1, 2, 3] { assert!(run(threads) == base, "{threads} threads differ from 4") }
}

/// Every part of the cache is in the sim's hash: its tick, its deposits and
/// its edge (a change to any one part, even where the others hold nothing,
/// changes the hash).
#[test]
fn every_part_of_the_steady_cache_is_in_the_hash() {
    let mut sim = Sim::new(ground(16, 8, 4), Sky::afternoon());
    for _ in 0..6 { sim.step() }
    let bytes = fv_core::checkpoint::export(&sim);
    let h = sim.hash();
    let changed = |f: &dyn Fn(&mut fv_core::rad::Steady)| {
        let mut b = fv_core::checkpoint::import(&bytes);
        assert_eq!(b.hash(), h);
        f(b.light.steady.as_deref_mut().expect("the cache"));
        b.hash() != h
    };
    for k in 0..fv_core::rad::STEADY_PARTS {
        assert!(changed(&|s| s.traced[k] += 1), "part {k}: its tick");
        assert!(changed(&|s| s.parts[k].deposits[0][0] += 1), "part {k}: to_solid");
        assert!(changed(&|s| { let d = s.parts[k].deposits.last_mut().unwrap(); d[1] += 1 }), "part {k}: to_gas");
        assert!(changed(&|s| s.parts[k].edge[0].0 += 1), "part {k}: came in");
        assert!(changed(&|s| s.parts[k].edge[0].1 += 1), "part {k}: went out");
    }
}

/// An edit mid-round (a roof over the whole box, through `World::set`): the
/// next tick traces every part of the steady cache afresh (`Sim::writes_seen`),
/// so the ground under the roof is in shade at once, rather than each part
/// following on its own turn with the light of the world before the edit;
/// the books stay exact on every tick (the edit itself is off the books).
#[test]
fn after_an_edit_every_part_follows_it_on_the_next_tick_with_exact_books() {
    use fv_core::rad::{STEADY_EVERY, STEADY_PARTS};
    let mut sim = Sim::new(ground(16, 8, 4), Sky::afternoon());
    for _ in 0..6 { sim.step() }
    // The ground's surface in the middle of the box, 4 × 4 cells.
    let at: Vec<usize> = (6..10).flat_map(|y| (6..10).map(move |x| (x, y))).map(|(x, y)| sim.world.idx(x, y, 3)).collect();
    let part_on = |p: &fv_core::rad::SteadyPart| at.iter().map(|&i| p.get(i)[0]).sum::<i64>();
    let on_ground = |sim: &Sim| sim.light.steady.as_deref().unwrap().parts.iter().map(|p| part_on(p)).sum::<i64>();
    let before = on_ground(&sim);
    assert!(before > 0, "the afternoon sun and sky reach the ground");
    let kept = sim.light.steady.as_deref().unwrap().clone();
    let subs = sim.world.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for y in 0..16 { for x in 0..16 { sim.world.set(x, y, 6, stone) } }
    assert!(sim.steady_stale(), "an edit between ticks");
    // An edit is outside the books (it makes matter): from here on they
    // stay exactly where the edit left them.
    let gaps = (sim.energy_gap(), sim.mass_gap());
    assert!(gaps != (0, 0), "the edit is off the books");
    sim.step();
    assert_eq!((sim.energy_gap(), sim.mass_gap()), gaps, "the tick after the edit: books");
    assert_eq!(sim.first_impossible(), None);
    let st = sim.light.steady.as_deref().unwrap();
    for p in 0..STEADY_PARTS {
        assert_eq!(st.traced[p], sim.world.tick - 1, "part {p} traced on the tick after the edit");
        assert!(part_on(&st.parts[p]) < part_on(&kept.parts[p]), "part {p} is shaded by the roof");
    }
    let after = on_ground(&sim);
    assert!(after * 8 < before, "the tick after the edit the ground is in shade: {after} µJ against {before} µJ");
    // Then the parts take turns again, each tick one, with exact books.
    for t in 1..STEADY_EVERY {
        sim.step();
        assert_eq!((sim.energy_gap(), sim.mass_gap()), gaps, "tick {t} after the edit: books");
        assert!(!sim.steady_stale());
    }
}

#[test]
fn a_cell_full_of_any_substance_has_room_for_its_decay_energy() {
    // A cell's decay energy is an i64; only totals over many cells need the
    // books' i128. Keep at least 8× headroom per cell, so a cell that takes in a
    // neighbour's matter (two full cells' worth) and per-cell sums with its
    // other energies stay far from the limit.
    for s in table() {
        let full = s.full_mass.0 as i128 * s.nuclear.0 as i128;
        assert!(full * 8 <= i64::MAX as i128, "{}: {} µJ per cell", s.name, full);
    }
}

/// Low sun across a wide open patch: the beam walks many cells before it
/// meets the ground, and it must reach the ground everywhere, not stop on
/// the way and leave its light as heat in the air. Mean sunlight on the
/// ground in each 32-cell block stays within 5 % of the patch's mean.
#[test]
fn low_sun_lights_a_wide_flat_patch_evenly() {
    for elevation_deg in [7.0f64, 18.0] {
        let w = ground(128, 24, 3);
        let e = elevation_deg.to_radians();
        let (h, v) = (e.cos() / 2f64.sqrt(), -e.sin());
        let d = [h, h, v];
        let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let sun_dir = d.map(|c| (c / n * 65536.0) as i64);
        let mut sim = Sim::new(w, Sky { sun_w_m2: 900, sun_dir, sky_w_m2: 0, ..Sky::NIGHT });
        // The sky is traced in parts, one part a tick; side beams start at a
        // fresh point each round: the light summed over 16 rounds.
        let mut sum = vec![0i64; 128 * 128];
        for _ in 0..16 * fv_core::rad::STEADY_PARTS {
            sim.step();
            assert_eq!(sim.energy_gap(), 0);
            let w = &sim.world;
            for y in 0..128 { for x in 0..128 { let l = sim.light.incident[w.idx(x, y, 2)]; sum[y * 128 + x] += l[0] + l[1] + l[2] } }
        }
        let lit = |x: usize, y: usize| sum[y * 128 + x];
        let blocks: Vec<i64> = (0..4).flat_map(|by| (0..4).map(move |bx| (bx, by)))
            .map(|(bx, by)| (0..32).flat_map(|y| (0..32).map(move |x| (x, y))).map(|(x, y)| lit(bx * 32 + x, by * 32 + y)).sum())
            .collect();
        let mean = blocks.iter().sum::<i64>() / blocks.len() as i64;
        assert!(mean > 0, "sun at {elevation_deg}° reached the ground");
        for (i, b) in blocks.iter().enumerate() {
            assert!((b - mean).abs() * 20 <= mean, "sun at {elevation_deg}°: block {i} got {b}, the patch's mean {mean}; all {blocks:?}");
        }
    }
}

/// Skylight in a tall box reaches the ground, not the air: packets crossing
/// it at a slant used to run out of steps (200) and stop in mid-air, warming
/// it (27 Dec: 45 % of the visible light in a 128 × 128 box with 10 m of air
/// over flat soil, 2.6 % with 6.4 m in a 56 × 56 one). The air takes under
/// 1 % of the visible light absorbed, in a box 64 × 64 with 10 m of air.
#[test]
fn skylight_in_a_tall_box_lands_on_the_ground_not_in_the_air() {
    let n = 64;
    let mut w = World::new(n, n, 8 + 104, 7, celsius(10));
    let subs = w.subs.clone();
    for z in 0..8 { for y in 0..n { for x in 0..n { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 150, celsius(10), &subs)) } } }
    let mut sim = Sim::new(w, Sky { sky_w_m2: 3, ..Sky::NIGHT });
    sim.light.record_bands = true;
    let (mut air, mut all) = (0i64, 0i64);
    for _ in 0..2 * fv_core::rad::STEADY_PARTS {
        sim.step();
        assert_eq!(sim.energy_gap(), 0);
        for (i, c) in sim.world.cells.iter().enumerate() {
            let v = sim.light.absorbed[i][1];
            all += v;
            if c.substance == NONE { air += v }
        }
    }
    assert!(all > 0 && air * 100 < all, "the air took {air} µJ of {all} µJ of visible light absorbed");
}

/// Moonlight from a moon 33° up, its light running along y, on flat soil
/// under 2.8 m of air: the strip near the moonward side is lit only through
/// the box's side, and every row of it gets its share. The side beams used
/// to start from their cells' centres, landing 1.5 cells apart, so every
/// third row was dark (WO32's night camp: black streaks along the path).
#[test]
fn a_low_moon_through_the_side_lights_every_row_of_ground() {
    let n = 64;
    let mut w = World::new(n, n, 48, 5, celsius(10));
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, celsius(10), &subs);
    for z in 0..20 { for y in 0..n { for x in 0..n { w.set(x, y, z, soil) } } }
    let e = 33f64.to_radians();
    let one = 65_536f64;
    let sky = Sky { moon_uw_m2: 3_000, moon_dir: [0, (e.cos() * one) as i64, -(e.sin() * one) as i64], ..Sky::NIGHT };
    let mut sim = Sim::new(w, sky);
    let mut rows = vec![0i64; n];
    for _ in 0..4 * fv_core::rad::STEADY_PARTS {
        sim.step();
        let w = &sim.world;
        for y in 0..n { for x in 8..n - 8 { let l = sim.light.incident[w.idx(x, y, 19)]; rows[y] += l[0] + l[1] + l[2] } }
    }
    // The rows the side beams light (the top's begin about 43 rows in).
    let lit = &rows[2..34];
    let mean = lit.iter().sum::<i64>() as f64 / lit.len() as f64;
    let least = lit.iter().copied().min().unwrap() as f64;
    assert!(mean > 0.0 && least > 0.5 * mean, "rows 2..34 get {:?} µJ: the least {least} against a mean of {mean:.0}", lit);
}

/// Bug 71: open water in a closed box at one temperature stays at it, however
/// deep it is: what it emits is what it takes in. (Counting its own light
/// down into the bed as light it met, a film settled tens of degrees warm.)
#[test]
fn water_in_a_box_at_one_temperature_stays_at_it() {
    let (t, subs) = (celsius(15), table());
    for um in [29i64, 100, 1_000, 10_000] {
        let mut w = World::new(8, 8, 8, 1, t);
        for z in 0..8 { for y in 0..8 { for x in 0..8 {
            if [x, y, z].iter().any(|&v| v == 0 || v == 7) { w.set(x, y, z, Cell::solid_of(STONE, 1000, 2, t, &subs)) }
        } } }
        w.set(3, 3, 1, Cell::puddle_um(um, t, &subs));
        let mut light = Light::new(w.cells.len());
        let (mut sum, mut n) = (0i64, 0i64);
        for k in 0..4000 {
            w.tick += 1;
            radiate(&mut w, &Sky::NIGHT, &mut light);
            if k >= 2000 { sum += w.get(3, 3, 1).solid_temperature(&subs).0; n += 1 }
        }
        let off = (sum / n - t.0) as f64 / 1000.0;
        eprintln!("{um} um of water settled {off:+.2} K from the box around it");
        assert!(off.abs() < 3.0, "{um} um of water settled {off:+.1} K from the box around it");
    }
}

/// The same for films so thin that their depth is one, two or three units of
/// a cell's 1/65 536 (15 to 46 mg in a 10 cm cell). Each one's store is some
/// 0.1 J/K and it trades heat with the box over seconds, so what the box's
/// 1.5 J packets give it scatters its temperature by about 10 K; over 40,000
/// ticks (hundreds of those times) the mean is good to about half a kelvin,
/// and the curve of T⁴ holds it at most another half below the box. While
/// the film missed its bed's packets it settled at −23 °C in a box at 15 °C,
/// and with a whole face's emission (before bug 71's fix) at −188 °C.
#[test]
fn a_film_microns_thin_in_a_box_at_one_temperature_stays_near_it() {
    let (t, subs) = (celsius(15), table());
    for ug in [16_000i64, 23_000, 29_000, 38_000, 46_000] {
        let mut w = World::new(8, 8, 8, 1, t);
        for z in 0..8 { for y in 0..8 { for x in 0..8 {
            if [x, y, z].iter().any(|&v| v == 0 || v == 7) { w.set(x, y, z, Cell::solid_of(STONE, 1000, 2, t, &subs)) }
        } } }
        let mut film = Cell::puddle_um(100, t, &subs);
        film.water = Mass(ug * CELL_VOLUME_ML / 1_000);
        film.set_temperature(t, &subs);
        w.set(3, 3, 1, film);
        let mut light = Light::new(w.cells.len());
        let (mut sum, mut n) = (0i64, 0i64);
        for k in 0..42_000 {
            w.tick += 1;
            radiate(&mut w, &Sky::NIGHT, &mut light);
            if k >= 2_000 { sum += w.get(3, 3, 1).solid_temperature(&subs).0; n += 1 }
        }
        let off = (sum / n - t.0) as f64 / 1000.0;
        eprintln!("{ug} ug of water settled {off:+.2} K from the box around it");
        assert!(off.abs() < 3.0, "{ug} ug of water settled {off:+.1} K from the box around it");
    }
}

/// Bug 71: skylight goes into a pool as far as its own path through the water
/// allows: a cell of water takes in a few percent, not the share of a
/// slab-crossing at every cell.
#[test]
fn a_shallow_pool_lets_most_skylight_through_to_its_bed() {
    let (t, subs) = (celsius(15), table());
    let (n, st) = (16usize, Cell::solid_of(STONE, 1000, 2, t, &subs));
    let mut w = World::new(n, n, 4, 1, t);
    for y in 0..n { for x in 0..n {
        w.set(x, y, 0, st);
        let edge = x == 0 || y == 0 || x == n - 1 || y == n - 1;
        w.set(x, y, 1, if edge { st } else { Cell::puddle_um(100_000, t, &subs) });
    } }
    let sky = Sky { sky_w_m2: 500, ..Sky::NIGHT };
    let mut light = Light::new(w.cells.len());
    light.record_bands = true;
    let start = w.cells.clone();
    let (mut water, mut bed) = (0i64, 0i64);
    for _ in 0..200 {
        w.tick += 1;
        w.cells.copy_from_slice(&start);
        radiate(&mut w, &sky, &mut light);
        for y in 5..11 { for x in 5..11 {
            water += light.absorbed[w.idx(x, y, 1)][1];
            bed += light.absorbed[w.idx(x, y, 0)][1];
        } }
    }
    let share = water as f64 / (water + bed) as f64;
    eprintln!("skylight a full cell of water takes in: {share:.4} of what it and its bed do");
    // (3 % before bug 71's fix and after it; 9 % with a slab's share a cell.)
    assert!((0.02..0.05).contains(&share), "{share:.4}");
}

/// The ground's light under an even sky, in boxes of one footprint and
/// three heights (1.6, 3.2 and 6.4 m of air over the ground): the sky's light
/// comes in through the box's sides as well as its top, so the ground in the
/// middle reads the same however tall the box, and as on open ground: the
/// sky's visible share (55 %) of its W/m² on each face. Before the sides let
/// the sky in, a taller box gave its ground a narrower cone of sky (the
/// detailed window round a fire, WO28, 27 Dec: ×1.7 to 1.9 darker).
#[test]
fn the_ground_under_an_even_sky_reads_the_same_whatever_the_box_height() {
    for sky_w_m2 in [1i64, 6, 150] {
        let open = sky_w_m2 as f64 * 0.55;
        let mut got = Vec::new();
        for air in [16usize, 32, 64] {
            let n = 16;
            let mut sim = Sim::new(ground(n, 3 + air, 3), Sky { sky_w_m2, ..Sky::NIGHT });
            let ticks = 24 * fv_core::rad::STEADY_PARTS;
            let mut sum = 0i64;
            for _ in 0..ticks {
                sim.step();
                assert_eq!(sim.energy_gap(), 0, "{sky_w_m2} W/m², {air} cells of air: books");
                let w = &sim.world;
                for y in 4..12 { for x in 4..12 { let l = sim.light.incident[w.idx(x, y, 2)]; sum += l[0] + l[1] + l[2] } }
            }
            // µJ per cell per tick → W/m² (a 0.01 m² face, 0.05 s).
            let w_m2 = sum as f64 / (64 * ticks) as f64 * 1e-6 / 0.05 / 0.01;
            got.push(w_m2);
        }
        let bar = if sky_w_m2 >= 100 { 0.03 } else { 0.05 };
        for (k, &g) in got.iter().enumerate() {
            assert!((g / open - 1.0).abs() <= bar, "{sky_w_m2} W/m² of sky: the ground got {got:?} W/m² visible at 1.6, 3.2 and 6.4 m of air (box {k}); open ground gets {open:.3}");
        }
    }
}

/// Visible light on flat bare soil's tops in the middle of a box under an
/// even sky, W/m², over `ticks` ticks; `hill` puts a stone ridge 3 m high
/// along one side, `gap` cells from the middle patch.
fn soil_under_sky(n: usize, air: usize, sky_w_m2: i64, hill: Option<usize>) -> f64 {
    let mut w = World::new(n, n, 8 + air, 7, celsius(10));
    let subs = w.subs.clone();
    let soil = Cell::solid_of(SOIL, 1000, 150, celsius(10), &subs);
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(10), &subs);
    for z in 0..8 { for y in 0..n { for x in 0..n { w.set(x, y, z, soil) } } }
    let m = n / 2;
    if let Some(gap) = hill { for z in 8..8 + 30 { for y in 0..n { for x in m + gap..(m + gap + 6).min(n) { w.set(x, y, z, stone) } } } }
    let mut sim = Sim::new(w, Sky { sky_w_m2, ..Sky::NIGHT });
    let ticks = 10 * fv_core::rad::STEADY_PARTS;
    let (mut sum, mut cells) = (0i64, 0i64);
    for _ in 0..ticks {
        sim.step();
        assert_eq!(sim.energy_gap(), 0);
        let w = &sim.world;
        for y in m - 4..m + 4 { for x in m - 4..m + 4 { let l = sim.light.incident[w.idx(x, y, 7)]; sum += l[0] + l[1] + l[2]; cells += 1 } }
    }
    sum as f64 / cells as f64 * 1e-6 / 0.05 / 0.01
}

/// The lead's case (27 Dec): flat bare soil 56 × 56 cells under 3 W/m² of
/// sky reads the open sky's visible 1.65 W/m² in the middle within 5 %,
/// with 16 or 64 cells of air over it (it read 1.26 and 0.32 while the sky
/// came in only at the top).
#[test]
fn flat_soil_reads_the_open_sky_in_a_low_box_and_a_tall_one() {
    for air in [16, 64] {
        let got = soil_under_sky(56, air, 3, None);
        assert!((got / 1.65 - 1.0).abs() <= 0.05, "{air} cells of air: flat soil reads {got:.3} W/m², the open sky gives 1.65");
    }
}

/// And beside a hill (a stone ridge 3 m high, 1 m away) it reads less than
/// on open ground: the sky the ridge hides doesn't come in round it.
#[test]
fn soil_beside_a_hill_reads_less_than_open_ground() {
    let open = soil_under_sky(56, 40, 3, None);
    let beside = soil_under_sky(56, 40, 3, Some(10));
    assert!(beside < open * 0.9, "beside a 3 m ridge 1 m away {beside:.3} W/m², open {open:.3}");
}

/// Visible light on a tunnel's floor, µJ over `ticks` ticks: a stone box
/// (2 m of stone, 1.2 m of air over it) with a tunnel 40 cm square running
/// in 1.6 m from the box's x− side, its mouth open at the side under the
/// stone; `flooded` fills it with water. The stone is bonded: loose, its
/// roof sinks into the water in a tick and opens the tunnel to the sky.
fn tunnel_floor_light(flooded: bool, ticks: u64) -> i64 {
    let (n, nz) = (24, 32);
    let mut w = World::new(n, n, nz, 11, celsius(10));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(10), &subs);
    for z in 0..20 { for y in 0..n { for x in 0..n { w.set(x, y, z, stone) } } }
    let water = Cell::puddle(CELL_MM, celsius(10), &subs);
    for z in 8..12 { for y in 10..14 { for x in 0..16 { w.set(x, y, z, if flooded { water } else { Cell::air(celsius(10), &subs) }) } } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky { sky_w_m2: 150, ..Sky::NIGHT });
    let mut lit = 0i64;
    for _ in 0..ticks {
        sim.step();
        assert_eq!(sim.energy_gap(), 0);
        let w = &sim.world;
        for y in 10..14 { for x in 0..16 { let l = sim.light.incident[w.idx(x, y, 8)]; lit += l[0] + l[1] + l[2] } }
    }
    lit
}

/// A tunnel whose mouth opens at the box's side under the ground sees no
/// sky: the land outside rises above it (rad::Horizon), dry or flooded.
/// Before the horizon, the sky's light came in through every open side cell.
#[test]
fn a_tunnel_open_at_the_side_under_the_ground_gets_no_skylight() {
    for flooded in [false, true] {
        let lit = tunnel_floor_light(flooded, 2 * fv_core::rad::STEADY_PARTS as u64);
        assert_eq!(lit, 0, "flooded {flooded}: the tunnel's floor got {lit} µJ of visible light");
    }
}

/// A box of a generated valley by its river, `bricks` bricks, with `edits`;
/// the box knows its generator, so the land beyond its sides is the valley's.
fn valley_box(edits: &fv_core::gen::Edits) -> (Sim, [i32; 3]) {
    use fv_core::gen::{Generator, Params};
    let g = Generator::new(0x5eed_0f_7a11e7, Params::default());
    let y = 400;
    let rx = g.river_x(y);
    let ground = (0..32).map(|dx| g.height(rx - 8 + dx, y)).min().unwrap();
    let corner = [(rx - 8).div_euclid(8) as i32, (y - 16).div_euclid(8) as i32, (ground - 8).div_euclid(8) as i32];
    let size = [4, 4, 6];
    let mut w = g.world(edits, corner, size);
    w.gen = Some(Box::new(fv_core::world::GenSource::new(g.clone(), corner, edits.clone()).with_box(size)));
    (Sim::new(w, Sky { sky_w_m2: 150, ..Sky::NIGHT }), corner)
}

/// The lowest open cell of side `side`'s edge column `along`.
fn lowest_open(w: &World, side: usize, along: usize) -> Option<usize> {
    let (axis, dir) = fv_core::rad::SIDES[side];
    let edge = if dir < 0 { 0 } else { [w.nx, w.ny][axis] - 1 };
    let (x, y) = if axis == 0 { (edge, along) } else { (along, edge) };
    let top = (0..w.nz).rev().find(|&z| w.get(x, y, z).opaque(&w.subs))?;
    (top + 1 < w.nz).then_some(top + 1)
}

/// In a generated valley the land beyond a box's sides is the valley's: the
/// ground by the river sees its banks rise (a horizon above level), and a
/// stone pillar built just outside raises it further.
#[test]
fn a_box_in_a_valley_sees_its_banks_and_what_is_built_beside_it() {
    let (mut sim, corner) = valley_box(&fv_core::gen::Edits::new());
    sim.step();
    let w = &sim.world;
    let h = &sim.light.horizon;
    // Along both x sides (across the valley): the ground beside the river
    // sees the bank rise above level somewhere.
    let mut most = i32::MIN;
    for side in 0..2 { for a in 0..w.ny {
        if let Some(z) = lowest_open(w, side, a) { if h.at(side, a, z) != fv_core::rad::HORIZON_CLOSED { most = most.max(h.at(side, a, z)) } }
    }}
    assert!(most > 0, "the banks don't rise above level: highest sine {most} (Q16)");
    // A stone pillar 3 cells beyond the x+ side, at the middle row, from
    // the ground to 3 m above the box's floor.
    let (a, z) = (16, lowest_open(w, 1, 16).expect("open ground") + 6);
    let before = h.at(1, a, z);
    let g = sim.world.gen.as_deref().unwrap();
    let (gx, gy) = (corner[0] as i64 * 8 + 32 + 2, corner[1] as i64 * 8 + a as i64);
    let mut e = fv_core::gen::Edits::new();
    let subs = sim.world.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(10), &subs);
    let z0 = corner[2] as i64 * 8;
    for gz in g.gen.height(gx, gy)..z0 + 30 { e.set(&g.gen, gx, gy, gz, g.gen.quiet(&stone, gz)) }
    let (mut built, _) = valley_box(&e);
    built.step();
    let after = built.light.horizon.at(1, a, z);
    assert!(before != fv_core::rad::HORIZON_CLOSED && after > before, "a pillar 3 m tall 30 cm away: the horizon's sine went from {before} to {after} (Q16)");
}
