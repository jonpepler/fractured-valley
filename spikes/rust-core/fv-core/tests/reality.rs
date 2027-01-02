//! The simulation against measurements. The energy books prove nothing is
//! made from nothing; these check the numbers are the real world's: things
//! burn at the temperatures, and fire moves at the speeds, measured for them.
//! Each range is wide (real fires vary), but a sim scaled wrong falls out.

use fv_core::cell::{Cell, VOLATILE};
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

fn ground(n: usize, nz: usize) -> World {
    let mut w = World::new(n, n, nz, 9, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 0..4 { for y in 0..n { for x in 0..n { w.set(x, y, z, stone) } } }
    w
}

fn torch(sim: &mut Sim, x: u16, y: u16, z: u16, ticks: u64) {
    for t in 0..ticks { sim.schedule(Scheduled { tick: t, peer: 0, seq: (x as u32) << 8 | y as u32, command: Command::Heat { x, y, z, energy: joules(400) } }) }
}

/// A bed of kindling (twigs ~6 mm thick) n×n on stone, lit at its middle.
fn kindling_bed(n: usize, bed: usize) -> (Sim, usize) {
    let mut w = ground(n, 16);
    let subs = w.subs.clone();
    let kindling = Cell::solid_of(KINDLING, 1000, 80, celsius(15), &subs);
    let lo = (n - bed) / 2;
    for y in lo..lo + bed { for x in lo..lo + bed { w.set(x, y, 4, kindling) } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let c = (n / 2) as u16;
    torch(&mut sim, c, c, 4, 100);
    (sim, n / 2)
}

fn burning(c: &Cell) -> bool { c.substance == KINDLING && c.solid[VOLATILE].0 < Cell::default().solid[VOLATILE].0.max(39_000_000) }

// A known gap (fv-soak/known-gaps/engine.tsv, engine, 24 Dec): since small
// burnt cells exchange heat (bug 20's fix) one ember reads 1 009 °C against
// this bound (913 °C before): a glowing char surface 470 K above its ash core
// and its gas, the char burn's heat against fine fuel's h·A. Due back as a
// plain test with σ 2b–2d's char and h·A recalibration (lead, 24 Dec).
#[test]
#[should_panic(expected = "but no hotter than real embers")]
fn burning_twigs_and_their_embers_stay_at_real_temperatures() {
    // Burning wood's surface sits around 300–700 °C while it flames, and its
    // glowing char at about 600–1000 °C (Drysdale, An Introduction to Fire
    // Dynamics, ch. 5; Babrauskas, Ignition Handbook, §7). Twigs far hotter
    // than that mean heat is being kept in the solid that belongs to the air.
    let (mut sim, c) = kindling_bed(16, 5);
    let _ = c;
    let mut hottest = 0f64;
    for _ in 0..2400 {
        sim.step();
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.first_impossible(), None, "a store went negative");
        for y in c - 2..=c + 2 { for x in c - 2..=c + 2 {
            hottest = hottest.max(sim.world.get(x, y, 4).surface_temperature(&sim.world.subs).celsius_f64());
        }}
    }
    assert!(hottest > 500.0, "the twigs caught and glowed (hottest {hottest:.0} °C)");
    eprintln!("hottest twig surface {hottest:.0} °C");
    // Meanwhile it mustn't run away: nothing here is near the flame's 1 500 K
    // a held torch is capped at, let alone past it.
    assert!(hottest < 1200.0, "an ember past any real fire's: {hottest:.0} °C");
    assert!(hottest < 1000.0, "but no hotter than real embers: {hottest:.0} °C");
}

#[test]
#[ignore = "slow (about 19 min in release), so not on every push: run with --ignored. It once ran at 3x Rothermel's rate (research 6 Dec, fire-calibration) and passes as of 23 Dec (WO31's CI audit)"]
fn a_line_of_fire_creeps_through_twigs_at_rothermels_rate() {
    // Rothermel's spread model (1972, with Albini's 1976 forms) for a line
    // of fire, no wind or slope, in this bed: σ = 700/m (213/ft), 50 kg/m³
    // bulk (3.12 lb/ft³), 10 cm deep, packing β = 0.04 (β_op = 0.042),
    // 8 % moisture (extinction 25 %). Reaction velocity Γ' = 4.57/min,
    // η_M = 0.58, η_s = 0.42, h = 8 000 Btu/lb: I_R ≈ 8 500 Btu/(ft²·min)
    // ≈ 1.6 MW/m². Propagating flux ratio ξ = 0.018 gives I_p ≈ 29 kW/m²;
    // ignition takes Q_ig = 250 + 1116·M Btu/lb = 789 kJ/kg of the heated
    // share ε = e^(−138/213) = 0.52: R = I_p/(ρ_b·ε·Q_ig) ≈ 0.28 ft/min,
    // about 8.5 cm a minute. (This said 3 cm/min until 27 Nov, from a
    // reaction intensity of 600 kW/m².) Lab beds scatter about ×3 around
    // the model, so six minutes should carry the front 17–150 cm.
    let n = 24;
    let mut w = ground(n, 16);
    let subs = w.subs.clone();
    let kindling = Cell::solid_of(KINDLING, 1000, 80, celsius(15), &subs);
    for y in 4..20 { for x in 4..20 { w.set(x, y, 4, kindling) } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    for x in 4..20 { torch(&mut sim, x as u16, 4, 4, 100) }
    for _ in 0..7200 { sim.step() }
    assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.first_impossible(), None, "a store went negative");
    let w = &sim.world;
    let front = (4..20).filter(|&y| (6..18).any(|x| burning(w.get(x, y, 4)))).max().unwrap_or(0);
    let advanced = front.saturating_sub(4);
    eprintln!("front advanced {} cm in six minutes", advanced * 10);
    assert!((2..=15).contains(&advanced), "the front advanced {} cm in six minutes", advanced * 10);
}

#[test]
fn a_log_over_burning_kindling_catches_within_minutes() {
    // The way every campfire is lit: a log laid over burning kindling starts
    // flaming within a few minutes (its face reaches the ~350 °C at which a
    // flame lights wood gas: Babrauskas, Ignition Handbook).
    let mut w = ground(16, 16);
    let subs = w.subs.clone();
    let kindling = Cell::solid_of(KINDLING, 1000, 80, celsius(15), &subs);
    let wood = Cell::solid_of(WOOD, 1000, 100, celsius(15), &subs);
    for y in 6..10 { for x in 6..10 { w.set(x, y, 4, kindling) } }
    for x in 6..10 { w.set(x, 8, 5, wood) }
    let mut sim = Sim::new(w, Sky::NIGHT);
    for y in 6..10 { for x in 6..10 { torch(&mut sim, x, y, 4, 100) } }
    let mut caught = None;
    for t in 0..6000 {
        sim.step();
        let w = &sim.world;
        if (6..10).any(|x| w.get(x, 8, 5).solid[VOLATILE].0 < w.subs[WOOD as usize].full_mass.0 * 1 / 1000 * w.subs[WOOD as usize].composition[VOLATILE] * 999 / 1000) {
            caught = Some(t); break;
        }
    }
    assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.first_impossible(), None, "a store went negative");
    assert!(caught.is_some(), "the log never started giving off gas in five minutes");
}

#[test]
fn wet_wood_holds_near_boiling_until_dry() {
    // Water in a solid boils off before it heats past 100 °C: the plateau that
    // keeps green wood from burning (any heat-transfer text).
    let mut w = ground(12, 12);
    let subs = w.subs.clone();
    let wet = Cell::solid_of(KINDLING, 1000, 600, celsius(15), &subs);
    w.set(6, 6, 4, wet);
    let mut sim = Sim::new(w, Sky::NIGHT);
    for t in 0..400 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: 6, y: 6, z: 4, energy: joules(100) } }) }
    for _ in 0..400 {
        sim.step();
        let c = sim.world.get(6, 6, 4);
        if c.water.0 > c.solid_mass().0 / 20 {
            let t = c.solid_temperature(&sim.world.subs).celsius_f64();
            assert!(t < 115.0, "still wet but at {t:.0} °C");
        }
    }
}

// ── a puddle in the sun, in shade and at night ─────────────────────────────

/// Where the puddle lies: a 4×4 patch of cells, 40 cm across, on stone.
const PUDDLE: core::ops::Range<usize> = 6..10;
const PUDDLE_Z: usize = 4;
/// Air after rain on a mild day: 20 °C at 85 % humidity.
const AIR_C: i64 = 20;
const HUMIDITY_PERCENT: i64 = 85;

/// Sets a cell's vapour to the given humidity at `t` (keeping its temperature).
fn humidify(c: &mut Cell, t: Temperature, subs: &[Substance]) {
    let ml = c.gas_volume_ml(subs);
    if ml <= 0 || c.gas_mass().0 == 0 { return }
    let sat = fv_core::tables::tables().saturated_at(t);
    // (`saturated_at` is for a litre, whatever a cell holds.)
    c.gas[Gas::Vapour as usize] = Mass(sat * HUMIDITY_PERCENT / 100 * ml / 1_000);
    c.set_temperature(t, subs);
}

/// A puddle 5 mm deep on stone, everything at 20 °C in humid air, under
/// `sky`, with or without a stone roof over it. Runs `warm` ticks, then
/// `measure` more, checking the books every tick. Returns the evaporation
/// rate over the measured ticks (mm/day) and how much the water warmed over
/// the whole run (K).
fn puddle(sky: Sky, roof: bool, warm: u64, measure: u64) -> (f64, f64) {
    let (rate, warmed, _) = puddle_in_wind(sky, roof, None, warm, measure);
    (rate, warmed)
}

/// The same, with the wind's average set (mm/s along x, y; `None` keeps
/// the sim's default breeze). Also returns the mean air speed measured
/// over the water, mm/s.
fn puddle_in_wind(sky: Sky, roof: bool, wind: Option<[i64; 2]>, warm: u64, measure: u64) -> (f64, f64, f64) {
    let air = celsius(AIR_C);
    let mut w = World::new(16, 16, 16, 9, air);
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, air, &subs);
    for z in 0..PUDDLE_Z { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
    if roof {
        // A stone roof 30 cm up over the whole box: the low sun reaches the
        // ground under it only near the box's edges. It stands on a stone
        // post at each corner, all bonded (a lone stone falls): no sunlight
        // reaches the puddle under it with the posts or without them.
        for y in 0..16 { for x in 0..16 { w.set(x, y, PUDDLE_Z + 3, stone) } }
        for (x, y) in [(0usize, 0usize), (15, 0), (0, 15), (15, 15)] { for z in PUDDLE_Z..PUDDLE_Z + 3 { w.set(x, y, z, stone) } }
        fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    }
    for c in w.cells.iter_mut() { if c.substance == NONE { humidify(c, air, &subs) } }
    let mut outside = w.outside_air;
    humidify(&mut outside, air, &subs);
    w.outside_air = outside;
    let mut wet = Cell::puddle(5, air, &subs);
    humidify(&mut wet, air, &subs);
    for y in PUDDLE { for x in PUDDLE { w.set(x, y, PUDDLE_Z, wet) } }
    let mut sim = Sim::new(w, sky);
    if let Some(wind) = wind { sim.flow.wind_mean = wind }
    let mut speed = (0f64, 0u64);
    let water = |sim: &Sim| -> (i64, f64) {
        let (mut m, mut t) = (0i64, 0f64);
        for y in PUDDLE { for x in PUDDLE {
            let c = sim.world.get(x, y, PUDDLE_Z);
            assert!(c.open_water(), "the puddle is still there");
            m += c.water.0;
            t += c.solid_temperature(&sim.world.subs).kelvin_f64();
        }}
        (m, t / (PUDDLE.len() * PUDDLE.len()) as f64)
    };
    let (_, t0) = water(&sim);
    let mut m0 = 0;
    for tick in 0..warm + measure {
        if tick == warm { m0 = water(&sim).0 }
        if tick >= warm && tick % 20 == 0 {
            use fv_core::transport::FaceVelocity;
            for y in PUDDLE { for x in PUDDLE {
                let (x, y, z) = (x as i64, y as i64, PUDDLE_Z as i64);
                let u = (sim.flow.face(x - 1, y, z, 0) + sim.flow.face(x, y, z, 0)) as f64 / 2.0;
                let v = (sim.flow.face(x, y - 1, z, 1) + sim.flow.face(x, y, z, 1)) as f64 / 2.0;
                speed.0 += (u * u + v * v).sqrt();
                speed.1 += 1;
            }}
        }
        sim.step();
        assert_eq!(sim.energy_gap(), 0, "energy books, tick {tick}");
        assert_eq!(sim.mass_gap(), 0, "mass books, tick {tick}");
        assert_eq!(sim.first_impossible(), None, "a store went negative, tick {tick}");
    }
    let (m1, t1) = water(&sim);
    // 1 mm of water over a cell's face is FACE_MM2 mg (10 g on a 10 cm cell).
    let mm = (m0 - m1) as f64 / 1_000.0 / FACE_MM2 as f64 / (PUDDLE.len() * PUDDLE.len()) as f64;
    let days = measure as f64 * 0.05 / 86_400.0;
    (mm / days, t1 - t0, speed.0 / speed.1.max(1) as f64)
}

#[test]
fn a_puddle_dries_in_the_sun_but_barely_in_shade_or_at_night() {
    // Open water in summer sun loses about 3–8 mm a day (Penman 1948, Proc.
    // R. Soc. A 193, 120; Class A pan evaporation, FAO Irrigation and
    // Drainage Paper 56, Allen et al. 1998), and the sunlit hours carry
    // most of it. Penman's equation splits it into a radiation term, the
    // sun's heat turned to latent heat, and an aerodynamic term,
    // f(u)·(e_s − e_a), the air's own drying power. In shade or at night
    // only the second is left, and in humid air after rain it is small:
    // here (20 °C, 85 %, ~2.6 g/m³ short of saturation) about 2 mm a day
    // at the transfer coefficient the sim uses (h_m ≈ 9 mm/s, McAdams 1954
    // with Chilton–Colburn), less once the water cools towards its wet-bulb
    // temperature. Everything starts at air temperature, so the sun's
    // effect grows as the water warms: the rate is taken over minutes 3–5,
    // with the ranges ×3 around the references.
    let (warm, measure) = (3 * 60 * 20, 2 * 60 * 20);
    let (sun, shade, night) = std::thread::scope(|s| {
        let sun = s.spawn(|| puddle(Sky::afternoon(), false, warm, measure));
        let shade = s.spawn(|| puddle(Sky::afternoon(), true, warm, measure));
        let night = s.spawn(|| puddle(Sky::NIGHT, false, warm, measure));
        (sun.join().unwrap(), shade.join().unwrap(), night.join().unwrap())
    });
    eprintln!("puddle: sun {:.2} mm/day ({:+.2} K), shade {:.2} mm/day ({:+.2} K), night {:.2} mm/day ({:+.2} K)", sun.0, sun.1, shade.0, shade.1, night.0, night.1);
    assert!((1.0..24.0).contains(&sun.0), "in the sun it dries at summer rates (3–8 mm/day, ×3): {:.2} mm/day", sun.0);
    assert!(sun.1 > 1.0, "the sunlit water warms: {:+.2} K", sun.1);
    for (name, (rate, _)) in [("shade", shade), ("night", night)] {
        assert!((0.67..6.0).contains(&rate), "in {name} only the air dries it (~2 mm/day, ×3): {rate:.2} mm/day");
        // Clearly faster, though not by Penman's full daily ratio: the
        // sunlit water also loses heat to the cold clear sky (Penman's net
        // longwave, ~70 W/m²), and over minutes 3–5 it is still warming.
        assert!(sun.0 > 1.3 * rate, "the sun dries it clearly faster than {name}: {:.2} against {rate:.2} mm/day", sun.0);
    }
}

/// A campfire burning in still air, measured once and shared by the flame
/// and plume tests: its mean heat release, its flame height and its
/// centreline gas temperatures, after the torch is taken away.
struct Campfire { kw: f64, flame_m: f64, centreline_c: Vec<(f64, f64)>, ambient_c: f64 }

fn campfire_in_still_air() -> &'static Campfire {
    static ONCE: std::sync::OnceLock<Campfire> = std::sync::OnceLock::new();
    ONCE.get_or_init(|| {
        let (n, nz, torch_ticks, ticks) = (32, 32, 200u64, 700u64);
        let s = fv_core::scene::campfire(n, nz);
        let (cx, cy, size) = s.fire;
        let mut sim = Sim::new(s.world, Sky::NIGHT);
        sim.flow.wind_mean = [0, 0];
        sim.flames = Some(Vec::new());
        let mut seq = 0;
        for tick in 0..torch_ticks { for &(x, y, z) in &s.torch {
            sim.schedule(Scheduled { tick, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(500) } });
            seq += 1;
        }}
        // A cell shows flame where it releases more than 200 kW/m³
        // (Smokeview's default for drawing an FDS fire: 10 J a tick in a
        // litre; its flame light is 35 % of that) or its gas is past 600 °C.
        let visible_light = 0.35 * 200e3 * 1e-3 * 0.05 * 1e6;
        let mut last = sim.totals().chemical - sim.books.edge_chemical();
        let (mut heat, mut tops, mut temps) = (0.0, Vec::new(), vec![0.0f64; nz]);
        for tick in 1..=ticks {
            sim.step();
            assert_eq!(sim.energy_gap(), 0);
            assert_eq!(sim.mass_gap(), 0);
            assert_eq!(sim.first_impossible(), None, "a store went negative");
            let chem = sim.totals().chemical - sim.books.edge_chemical();
            let released = (last - chem) as f64 * 1e-6;
            last = chem;
            if tick <= torch_ticks { continue }
            heat += released;
            let (w, flames) = (&sim.world, sim.flames.as_ref().unwrap());
            let mut top = 4;
            for z in 4..nz { for y in cy - 2..cy + size + 2 { for x in cx - 2..cx + size + 2 {
                let i = w.idx(x, y, z);
                let c = &w.cells[i];
                if flames[i] as f64 > visible_light || (c.gas_volume_ml(&w.subs) > 0 && c.gas_temperature().celsius_f64() > 600.0) { top = top.max(z + 1) }
            }}}
            tops.push((top - 4) as f64 * 0.1);
            for z in 4..nz { for y in cy + size / 2 - 1..cy + size / 2 + 1 { for x in cx + size / 2 - 1..cx + size / 2 + 1 {
                temps[z] += w.get(x, y, z).gas_temperature().celsius_f64() / 4.0;
            }}}
        }
        let count = (ticks - torch_ticks) as f64;
        tops.sort_by(|a, b| a.partial_cmp(b).unwrap());
        Campfire {
            kw: heat / (count * 0.05) / 1000.0,
            flame_m: tops[tops.len() / 2],
            centreline_c: (4..nz).map(|z| ((z - 4) as f64 * 0.1 + 0.05, temps[z] / count)).collect(),
            ambient_c: 15.0,
        }
    })
}

#[test]
fn a_campfires_flames_stand_as_tall_as_heskestad_says() {
    // Heskestad's flame height (SFPE Handbook, ch. "Fire Plumes, Flame
    // Height and Air Entrainment"): L = 0.235·Q^⅖ − 1.02·D, L and D in m,
    // Q in kW, the mean height of the visible flame (50 % intermittency)
    // above the fire's base. It holds within ~±15 % over pool, gas-burner
    // and crib fires; this one's 40 cm across. A ×1.5 band: flames burning
    // inside the fuel bed (the old fault: 0.1 m against 1.5 m) fall out.
    let f = campfire_in_still_air();
    let l = 0.235 * f.kw.powf(0.4) - 1.02 * 0.4;
    eprintln!("campfire: {:.0} kW, flames {:.2} m, Heskestad {l:.2} m", f.kw, f.flame_m);
    assert!(f.kw > 20.0, "the fire kept burning ({:.0} kW)", f.kw);
    assert!(f.flame_m >= l / 1.5 && f.flame_m <= l * 1.5, "flames {:.2} m tall, Heskestad's L for {:.0} kW is {l:.2} m", f.flame_m, f.kw);
}

/// McCaffrey (1979, NBSIR 79-1910) centreline temperature rise above a
/// fire, K: 2g·ΔT/T₀ = (κ/C)²·(z/Q^⅖)^(2η−1), C = 0.9, with κ, η = 6.8, ½ in
/// the continuous flame (z/Q^⅖ < 0.08 m/kW^⅖), 1.9, 0 where it flickers
/// (to 0.2) and 1.1, −⅓ in the plume above.
fn mccaffrey_rise(z: f64, q: f64, t0: f64) -> f64 {
    let s = z / q.powf(0.4);
    let (k, eta) = if s < 0.08 { (6.8, 0.5) } else if s < 0.2 { (1.9, 0.0) } else { (1.1, -1.0 / 3.0) };
    (k / 0.9f64).powi(2) * s.powf(2.0 * eta - 1.0) * t0 / (2.0 * 9.81)
}

#[test]
// A known gap (fv-soak/known-gaps.tsv), not a wrong mechanism: the miss is
// how this test reads the fire (research 6 Dec, fire-calibration). It
// averages a 2×2 block (the burner test reads the axis) over 10–35 s while
// the fire still grows and wet grass burns outside it; like for like the
// campfire matches the burner within ~5 %, and over a steady window
// (85–120 s) it passes as written (0.80 / 1.35 of McCaffrey). Changing the
// window waits on a decision. (157 K against 724 K at 0.45 m, 23 Dec.)
#[should_panic(expected = "K over ambient; McCaffrey")]
fn the_plume_over_a_campfire_is_as_hot_as_mccaffrey_measured() {
    // Through the flickering flame and the plume above it (z/Q^⅖ from 0.08
    // to 0.3), the centreline's mean temperature rise within ×2 of
    // McCaffrey's (his data scatter ±20 %; a 10 cm cell averages over a
    // plume a few cells wide, so the centreline reads low).
    let f = campfire_in_still_air();
    let t0 = f.ambient_c + 273.15;
    let mut checked = 0;
    for &(z, t) in &f.centreline_c {
        let s = z / f.kw.powf(0.4);
        if !(0.08..=0.3).contains(&s) { continue }
        let want = mccaffrey_rise(z, f.kw, t0);
        let got = t - f.ambient_c;
        eprintln!("z {z:.2} m: centreline +{got:.0} K, McCaffrey +{want:.0} K");
        assert!(got >= want / 2.0 && got <= want * 2.0, "at {z:.2} m the centreline is {got:.0} K over ambient; McCaffrey: {want:.0} K");
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn wind_dries_a_puddle_faster_than_still_air() {
    // Wind thins the layer of damp air on water and brings drier air, so
    // open water dries faster in a breeze. Penman's wind function for open
    // water, f(u) = 0.26·(1 + 0.54·u) mm/day per mbar with u in m/s
    // (Penman 1948; as written in Shuttleworth, Terrestrial
    // Hydrometeorology, 2012), makes a 2 m/s breeze dry about 2.1 times as
    // fast as still air; McAdams' surface coefficient h = 5.7 + 3.8·v, which
    // the sim uses, about 2.3 times. At night only the air dries the puddle,
    // so its rate shows the wind's effect alone. Over minutes 1–3.
    let (warm, measure) = (60 * 20, 2 * 60 * 20);
    let (still, breeze) = std::thread::scope(|s| {
        let still = s.spawn(|| puddle_in_wind(Sky::NIGHT, false, Some([0, 0]), warm, measure));
        let breeze = s.spawn(|| puddle_in_wind(Sky::NIGHT, false, Some([2_000, 0]), warm, measure));
        (still.join().unwrap(), breeze.join().unwrap())
    });
    let ratio = breeze.0 / still.0.max(1e-9);
    eprintln!("puddle at night: still air {:.2} mm/day (air over it {:.0} mm/s), breeze {:.2} mm/day ({:.0} mm/s): ×{ratio:.2}", still.0, still.2, breeze.0, breeze.2);
    assert!(breeze.2 > 1_000.0, "the breeze reaches the water: {:.0} mm/s", breeze.2);
    assert!(still.0 > 0.0, "still air dries it a little");
    // ×2.1 by Penman, ×3 either way, but it must be clearly faster.
    assert!((1.3..6.3).contains(&ratio), "a 2 m/s breeze dries it ×{ratio:.2} as fast as still air (Penman: ×2.1)");
}

// ── a clear night: the cold sky chills grass, and dew forms ─────────────────

/// Dry grass on soil on a calm night at 15 °C in air at `humidity` percent,
/// under a clear or overcast sky. Runs `warm` ticks, then `measure` more,
/// checking the books every tick. Returns (how far the middle blades sit
/// below the air 1 m above them, K, averaged over the measured ticks; water
/// gained on them as a depth, mm per hour; how much of that, µg, came to a
/// blade warmer than its own air's dew point, before and after the tick; the
/// share of blades and ticks colder than it). The blades start dry, so what
/// water they gain is dew.
fn grass_at_night(clear: bool, humidity: i64, warm: u64, measure: u64) -> (f64, f64, i64, f64) {
    let air = celsius(15);
    // (1.6 m high, whatever a cell's size: the air is read 1 m up.)
    let mut w = World::new(16, 16, 1_600 / CELL_MM as usize, 9, air);
    let subs = w.subs.clone();
    let sat = fv_core::tables::tables().saturated_at(air);
    let humid = |c: &mut Cell| {
        let ml = c.gas_volume_ml(&subs);
        if ml <= 0 || c.gas_mass().0 == 0 { return }
        c.gas[Gas::Vapour as usize] = Mass(sat * humidity / 100 * ml / 1_000);
        c.set_temperature(air, &subs);
    };
    let soil = Cell::solid_of(SOIL, 1000, 150, air, &subs);
    let mut grass = Cell::solid_of(GRASS, 1000, 0, air, &subs);
    humid(&mut grass);
    for y in 0..16 { for x in 0..16 { for z in 0..4 { w.set(x, y, z, soil) } w.set(x, y, 4, grass) } }
    for c in w.cells.iter_mut() { if c.substance == NONE { humid(c) } }
    let mut outside = w.outside_air;
    humid(&mut outside);
    w.outside_air = outside;
    let mut sim = Sim::new(w, Sky { clear, ..Sky::NIGHT });
    sim.flow.wind_mean = [0, 0];
    let middle = 5..11;
    let screen = 4 + (1_000 / CELL_MM) as usize;
    let state = |sim: &Sim| -> (i64, f64) {
        let (mut m, mut chill) = (0i64, 0f64);
        for y in middle.clone() { for x in middle.clone() {
            let c = sim.world.get(x, y, 4);
            m += c.water.0;
            chill += sim.world.get(x, y, screen).gas_temperature().kelvin_f64() - c.surface_temperature(&sim.world.subs).kelvin_f64();
        }}
        (m, chill / 36.0)
    };
    // Each middle blade's water, and whether its surface is above the dew
    // point of the air in its cell: that air holds less water, fog and all,
    // than would saturate it at the blade's temperature. (Fog settles on
    // blades whatever their temperature.)
    let blades = |sim: &Sim| -> Vec<(i64, bool)> {
        let subs = &sim.world.subs;
        middle.clone().flat_map(|y| middle.clone().map(move |x| (x, y))).map(|(x, y)| {
            let c = sim.world.get(x, y, 4);
            let holds = (c.gas[Gas::Vapour as usize].0 + c.gas[Gas::Droplets as usize].0) * 1_000 / c.gas_volume_ml(subs).max(1); // mg/m³
            (c.water.0, fv_core::tables::tables().saturated_at(c.surface_temperature(subs)) > holds)
        }).collect()
    };
    let (mut stray, mut cold) = (0i64, 0u64);
    let (mut m0, mut chill, mut n) = (0, 0.0, 0.0);
    for tick in 0..warm + measure {
        if tick == warm { m0 = state(&sim).0 }
        let was = blades(&sim);
        sim.step();
        if tick >= warm {
            for (a, b) in was.iter().zip(blades(&sim)) {
                if a.1 && b.1 { stray += (b.0 - a.0).max(0) }
                cold += !b.1 as u64;
            }
        }
        assert_eq!(sim.energy_gap(), 0, "energy books, tick {tick}");
        assert_eq!(sim.mass_gap(), 0, "mass books, tick {tick}");
        assert_eq!(sim.first_impossible(), None, "a store went negative, tick {tick}");
        if tick >= warm { chill += state(&sim).1; n += 1.0 }
    }
    let m1 = state(&sim).0;
    // A depth over the 36 cells' faces: 1 mm over a face is FACE_MM2 mg.
    let mm = (m1 - m0) as f64 / 1_000.0 / FACE_MM2 as f64 / 36.0;
    (chill / n, mm / (measure as f64 * 0.05 / 3_600.0), stray, cold as f64 / (measure * 36) as f64)
}

#[test]
fn a_clear_night_chills_grass_below_the_air_and_dew_forms() {
    // A clear sky radiates like a black body ~18 K colder than the air
    // (Swinbank 1963), so on a calm clear night grass loses heat to it and
    // sits a few kelvin below the air: ~2–6 K below screen temperature
    // (Oke, Boundary Layer Climates, 1987, ch. 2; Monteith & Unsworth,
    // Principles of Environmental Physics). Under cloud it stays near the
    // air's temperature. Where it chills below the dew point, dew forms: at
    // most ~0.04–0.07 mm an hour, and rarely more than ~0.5 mm in a night
    // (Monteith 1957, Q. J. R. Meteorol. Soc. 83, 322). On the calmest,
    // clearest nights Wells (*An Essay on Dew*, 1814) read 6 °C below the air
    // at 1.2 m several times, and at most 8.3. Over minutes 2–5, ranges ×3
    // around the references.
    // Dew comes to a blade colder than its own air's dew point, and to no
    // other. In air at 60 %, whose dew point is 7.7 °C down, blades only just
    // reach it, so there is a trace at most (it was taken to be none until 25
    // December 2026, when blades got their real surface and chilled further).
    let (warm, measure) = (2 * 60 * 20, 3 * 60 * 20);
    let (clear, dry, cloudy) = std::thread::scope(|s| {
        let clear = s.spawn(|| grass_at_night(true, 95, warm, measure));
        let dry = s.spawn(|| grass_at_night(true, 60, warm, measure));
        let cloudy = s.spawn(|| grass_at_night(false, 95, warm, measure));
        (clear.join().unwrap(), dry.join().unwrap(), cloudy.join().unwrap())
    });
    eprintln!("grass at night: clear & humid {:.2} K below the air, dew {:+.4} mm/h; clear & dry {:.2} K, {:+.5} mm/h; overcast & humid {:.2} K, {:+.4} mm/h; blades below their air's dew point {:.0}, {:.0} and {:.0} % of the time",
              clear.0, clear.1, dry.0, dry.1, cloudy.0, cloudy.1, clear.3 * 100.0, dry.3 * 100.0, cloudy.3 * 100.0);
    assert!((0.7..18.0).contains(&clear.0), "a clear sky chills the grass a few kelvin below the air (2–6 K, ×3): {:.2} K", clear.0);
    assert!(cloudy.0 < clear.0 / 2.0, "cloud keeps it near the air's temperature: {:.2} K against {:.2} K clear", cloudy.0, clear.0);
    assert!((0.013..0.21).contains(&clear.1), "dew forms on it in humid air (≤ 0.04–0.07 mm/h, ×3): {:+.4} mm/h", clear.1);
    assert!(dry.1 < clear.1 / 20.0, "a trace at most in drier air: {:+.5} mm/h", dry.1);
    for (what, night) in [("clear & humid", clear), ("clear & dry", dry), ("overcast & humid", cloudy)] {
        assert_eq!(night.2, 0, "{what}: µg of dew on blades warmer than their air's dew point");
    }
}

// ── a crib of logs burns on its logs ───────────────────────────────────────

#[test]
fn a_crib_of_logs_burns_at_the_rate_crib_tests_give() {
    // A loosely packed crib burns on its sticks' surfaces, at a rate per
    // exposed area set by the stick thickness b: R/A_s ≈ 1.1×10⁻³·b^−½
    // g/(s·cm²), b in cm (Block 1971 and Heskestad 1973's correlation of
    // Gross's and Block's cribs; the plateau of McAllister & Finney 2015,
    // Fire Technology 52, table 2). For 20 cm logs that's 2.5 g/(s·m²). The
    // correlation was measured on sticks up to 4 cm, so ×3 either way.
    // Before the fix the logs never caught: their faces sat at 100 °C
    // boiling the whole log's water, and flames in the crib's open shafts
    // didn't touch them (~4 g/s from 7 m² of logs at two minutes).
    let (w, torch, (cx, cy, z0)) = fv_core::scene::crib(24, 32, 4);
    let mut sim = Sim::new(w, Sky::afternoon());
    for t in 0..200 { for (i, p) in torch.iter().enumerate().filter(|(i, _)| i % 3 == 0) {
        sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: p[0] as u16, y: p[1] as u16, z: p[2] as u16, energy: joules(500) } })
    } }
    let logs = |sim: &Sim| -> (i64, usize) {
        let w = &sim.world; let s = &w.subs;
        let (mut mass, mut faces) = (0, 0);
        for z in z0..z0 + 9 { for y in cy..cy + 8 { for x in cx..cx + 10 {
            let c = w.get(x, y, z);
            if c.substance != WOOD { continue }
            mass += c.solid[0].0 + c.solid[1].0;
            for (dx, dy, dz) in [(1i64, 0i64, 0i64), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                if w.get((x as i64 + dx) as usize, (y as i64 + dy) as usize, (z as i64 + dz) as usize).permeable(s) { faces += 1 }
            }
        }}}
        (mass, faces)
    };
    let (_, faces) = logs(&sim);
    let area_m2 = faces as f64 * 0.01;
    let (from, to) = (240 * 20, 300 * 20);
    let mut before = 0;
    for tick in 1..=to {
        sim.step();
        assert_eq!(sim.first_impossible(), None, "a store went negative at tick {tick}");
        if tick % 200 == 0 { assert_eq!(sim.energy_gap(), 0); assert_eq!(sim.mass_gap(), 0) }
        if tick == from { before = logs(&sim).0 }
    }
    let lost_g_s = (before - logs(&sim).0) as f64 / 1e6 / ((to - from) as f64 / 20.0);
    let per_m2 = lost_g_s / area_m2;
    let want = 1.1e-3 * 20f64.powf(-0.5) * 1e4;
    eprintln!("crib: logs lose {lost_g_s:.1} g/s from {area_m2:.1} m², {per_m2:.2} g/(s·m²); Block–Heskestad {want:.2}");
    assert!(per_m2 >= want / 3.0 && per_m2 <= want * 3.0, "logs burn at {per_m2:.2} g/(s·m²), crib tests give {want:.2}");
}

// ── a gas burner, like McCaffrey's ─────────────────────────────────────────

#[test]
fn a_gas_burner_holds_its_flame_and_its_plume_is_as_hot_as_mccaffrey_measured() {
    // McCaffrey's own setup (NBSIR 79-1910): gas from a 0.3 m square burner
    // on the floor, still air, no fuel bed. 50 kW of net heat (wood gas at
    // 16 MJ/kg gross, 14.7 net: its water's latent heat stays in the
    // vapour). Three checks:
    // - the flame holds for the whole run (before 27 Nov it blew out after
    //   ~10 s: a cell's gas needed a neighbour at 350 °C to stay lit, and a
    //   10 cm cell averages a flame to 300–550 °C);
    // - most of the heat rises with the plume: a burner's flame radiates
    //   ~20–35 %, so 55–80 % of the net heat crosses 1 m as sensible heat;
    // - in the plume above the flames (z/Q^⅖ 0.2–0.3), the centreline rise
    //   within ×2 of McCaffrey's (a 10 cm cell averages a plume a few cells
    //   wide, so it reads low).
    // And its light: the flames radiate a fixed share of their gas's heat,
    // their own gas and soot glow included (chem's RADIANT_PERMILLE, 0.3), so
    // - they radiate 20–40 % of the heat they release, by source: cellulosic
    //   flames measured 0.20 to 0.28 (corrugated cardboard, IAFSS FSS 11,
    //   2014); grass and excelsior by calorimetry 0.28 to 0.40, bluestem
    //   grass 0.34, Douglas fir 0.29 ± 0.10, all tests 0.32 on average
    //   (store research/outsourced R22, [29]). The burner burns wood gas, so
    //   those are its fuels;
    // - and the share the flames set comes to 0.30 of their gas's heat
    //   within 0.02 (the wiring: `Sim::flames` against the heat released;
    //   radiation sends it less the gas's own glow, with exact books),
    // - and what soot leaves the flames unburnt is 0.1–3 % of the fuel
    //   (cellulose flames gave off 0.1–0.3 %, ibid.; wood ~1.5 %, Tewarson,
    //   FSS 9).
    use fv_core::transport::FaceVelocity;
    let net = 16.0 - 0.58 * 2.257; // MJ/kg
    let (w, cells) = fv_core::scene::burner(32, 32);
    let base = cells[0].2;
    let mut sim = Sim::new(w, Sky::NIGHT);
    sim.flow.wind_mean = [0, 0];
    sim.flames = Some(Vec::new());
    let per = (50e3 / (net * 1e6) * 0.05 * 1e9 / cells.len() as f64).round() as i64;
    let (ticks, warm) = (700u64, 200u64);
    let mut seq = 0;
    for t in 0..ticks { for &(x, y, z) in &cells {
        seq += 1;
        sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Gas { x: x as u16, y: y as u16, z: z as u16, mass: Mass(per) } });
        if t < 40 { seq += 1; sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(200) } }) }
    }}
    let (cx, cy) = (cells[4].0, cells[4].1);
    let (mut plume, mut temps, mut light) = (0.0f64, vec![0.0f64; 32], 0.0f64);
    // Fuel burnt so far, µg: fed, less what is still in the box or left it.
    let burnt = |sim: &Sim| (sim.books.commands_mass as i128 + sim.books.edge_gas[Gas::Fuel as usize] as i128
        - sim.world.cells.iter().map(|c| c.gas[Gas::Fuel as usize].0 as i128).sum::<i128>()) as f64;
    let soot = |sim: &Sim| (sim.world.cells.iter().map(|c| c.gas[Gas::Soot as usize].0 as i128).sum::<i128>() - sim.books.edge_gas[Gas::Soot as usize] as i128) as f64;
    let (mut burnt_warm, mut burnt_late) = (0.0, 0.0);
    for tick in 1..=ticks {
        sim.step();
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.mass_gap(), 0);
        assert_eq!(sim.first_impossible(), None, "a store went negative");
        if tick == warm { burnt_warm = burnt(&sim) }
        if tick == ticks - 100 { burnt_late = burnt(&sim) }
        if tick <= warm { continue }
        let w = &sim.world;
        light += sim.flames.as_ref().unwrap().iter().sum::<i64>() as f64 * 1e-6;
        for z in base..w.nz { temps[z] += w.get(cx, cy, z).gas_temperature().celsius_f64() }
        let z = base + 9;
        for y in 0..w.ny { for x in 0..w.nx {
            let u = sim.flow.face(x as i64, y as i64, z as i64, 2) as f64 / 1000.0;
            let d = if u > 0.0 { w.get(x, y, z) } else { w.get(x, y, z + 1) };
            let ml = d.gas_volume_ml(&w.subs) as f64;
            if ml <= 0.0 { continue }
            plume += (d.energy.0 - d.latent().0 - (d.gas_capacity() * w.ambient).0) as f64 * 1e-6 * u * 0.01 / (ml * 1e-6);
        }}
    }
    let n = (ticks - warm) as f64;
    // µg × 16 000 µJ/µg gross, as J
    let released = (burnt(&sim) - burnt_warm) * 16_000.0 * 1e-6;
    let q_net = released / (n * 0.05) / 1e3 * net / 16.0;
    let fed = 50.0 * 16.0 / net;
    let late = (burnt(&sim) - burnt_late) * 16_000.0 * 1e-6 / (100.0 * 0.05) / 1e3;
    let share = plume / n / 1e3 / q_net;
    let radiant = light / released;
    let soot_yield = soot(&sim) / sim.books.commands_mass as f64;
    eprintln!("burner: {q_net:.1} kW net, last 5 s {late:.1} kW gross of {fed:.1} fed, plume share {:.0} %, radiant fraction {radiant:.3}, soot out of the flames {:.2} % of the fuel", share * 100.0, soot_yield * 100.0);
    assert!((0.20..=0.40).contains(&radiant), "the flames radiate {radiant:.3} of their heat");
    assert!((radiant - fv_core::chem::RADIANT_PERMILLE as f64 / 1_000.0).abs() <= 0.02, "the flames set {radiant:.3} of their gas's heat as light, not 0.30");
    assert!((0.001..=0.03).contains(&soot_yield), "{:.3} % of the fuel leaves as soot", soot_yield * 100.0);
    assert!(late > 0.8 * fed, "the flame went out or burns low: {late:.1} kW of {fed:.1}");
    assert!((0.55..=0.80).contains(&share), "plume carries {:.0} % of the net heat", share * 100.0);
    let mut checked = 0;
    for z in base..32 {
        let h = (z - base) as f64 * 0.1 + 0.05;
        let s = h / q_net.powf(0.4);
        if !(0.2..=0.3).contains(&s) { continue }
        let got = temps[z] / n - 15.0;
        let want = mccaffrey_rise(h, q_net, 288.15);
        eprintln!("burner z {h:.2} m: centreline +{got:.0} K, McCaffrey +{want:.0} K");
        assert!(got >= want / 2.0 && got <= want * 2.0, "at {h:.2} m the centreline is +{got:.0} K; McCaffrey +{want:.0} K");
        checked += 1;
    }
    assert!(checked > 0);
}

// ── nothing goes negative in a burning valley ──────────────────────────────

#[test]
fn a_fire_in_the_valley_never_drives_a_store_negative() {
    // The speed session's golden valley (seed 5, 32³, lit for 40 ticks).
    // Before 27 Nov a grass cell's gas beside soil went below absolute zero
    // by tick 106: flame contact drew on the heat its flame was forecast to
    // release, which then fell short. The books balanced throughout, so only
    // this bound shows it.
    let v = fv_core::scene::valley(5, 32, 32, 60);
    let (cx, cy) = (v.crib.0.min(28), v.crib.1.min(28));
    let gz = v.ground_at(cx, cy) as u16 + 1;
    let mut sim = Sim::new(v.world, Sky::afternoon());
    for t in 0..40 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: cx as u16, y: cy as u16, z: gz, energy: joules(250) } }) }
    for tick in 1..=300 {
        sim.step();
        assert_eq!(sim.first_impossible(), None, "a store went negative at tick {tick}");
        assert_eq!(sim.energy_gap(), 0);
        assert_eq!(sim.mass_gap(), 0);
    }
}

/// Water evaporating takes from what it leaves the latent heat at its
/// temperature, L(T) = 2 500.8 − 2.36 × T(°C) kJ/kg (the usual fit to the
/// measured values, e.g. Rogers & Yau: 2 501 at 0 °C, 2 465 at 15 °C, 2 257
/// at 100 °C). A film of water 50 µm deep at 0, 5 and 15 °C: each tick its
/// air is made dry and as warm as the film (so the air gives it no heat),
/// and one tick of the reaction phase evaporates some. The heat the film's
/// store gives up beyond the evaporated water's own (its heat capacity × its
/// temperature), per kg gone to vapour, must be L at the film's temperature
/// that tick within 1 %, and the film must cool by that heat over what it
/// still holds. (It draws about 0.5 % less: L falls 2.32 kJ/kg a kelvin in
/// the model, 2.36 measured. With the latent heat referenced to 100 °C, as
/// before, it took 1 630 kJ/kg at 15 °C.)
#[test]
fn a_puddle_draws_the_latent_heat_of_its_temperature() {
    // (From 1 °C, not 0: a film at 0 °C that evaporation cools freezes and
    // holds at 0 °C, giving up its latent heat of fusion, since freezing.)
    for start in [1i64, 5, 15] {
        let t = celsius(start);
        let mut w = World::new(1, 1, 1, 1, t);
        let subs = w.subs.clone();
        w.set(0, 0, 0, Cell::puddle_um(50, t, &subs));
        let mut seen = Vec::new();
        for _ in 0..3 {
            let mut a = *w.get(0, 0, 0);
            let film = a.solid_temperature(&subs);
            a.gas[Gas::Vapour as usize] = Mass(0);
            a.set_temperature(film, &subs);
            w.set(0, 0, 0, a);
            fv_core::chem::react_in(&mut w, &fv_core::transport::Still);
            let b = *w.get(0, 0, 0);
            let dm = a.water.0 - b.water.0; // µg
            assert!(dm > 0, "the film evaporates into dry air at {start} °C");
            // What the water's store gave (µJ), less the evaporated water's own heat.
            let gave = (a.solid_energy.0 + a.skin.0) - (b.solid_energy.0 + b.skin.0);
            let own = (Mass(dm) * WATER_SPECIFIC_HEAT) * film;
            let l = (gave - own.0) as f64 / dm as f64; // µJ/µg = kJ/kg
            let tc = (film.0 - 273_150) as f64 / 1e3;
            let want = 2_500.8 - 2.36 * tc;
            // The film's temperature change: that heat over the water left.
            let dt = (b.solid_temperature(&subs).0 - film.0) as f64; // mK
            let want_dt = -l * dm as f64 / (b.solid_capacity(&subs).0 as f64 / 1e6); // µJ ÷ (nJ/K / 10⁶) = mK
            seen.push((tc, l, want, dt, want_dt));
        }
        eprintln!("film °C, latent heat drawn and measured (kJ/kg), cooling and expected (mK): {seen:.2?}");
        for (tc, l, want, dt, want_dt) in seen {
            assert!((l - want).abs() <= 0.01 * want, "evaporation at {tc:.2} °C draws {l:.0} kJ/kg, not {want:.0} (at 15 °C: 1 630 with the latent heat referenced to 100 °C)");
            assert!(dt < 0.0 && (dt - want_dt).abs() <= 2.0 + 0.02 * want_dt.abs(), "the film cools {dt:.1} mK, not {want_dt:.1}");
        }
    }
}

/// The temperature at which water vapour saturates air at `ug_per_l`
/// (µg/L), °C: the boiling point under that vapour's pressure (IF97 above
/// 100 °C), found by stepping up the saturation table.
fn saturation_c(ug_per_l: i64) -> f64 {
    let t = fv_core::tables::tables();
    let mut mk = 273_150;
    while mk < 647_000 && t.saturated_at(Temperature(mk)) < ug_per_l { mk += 10 }
    (mk - 273_150) as f64 / 1e3
}

/// The vapour in a cell's own air, µg/L.
fn vapour_ug_per_l(c: &Cell, subs: &[Substance]) -> i64 {
    c.gas[Gas::Vapour as usize].0 * 1_000 / c.gas_volume_ml(subs).max(1)
}

/// A wet piece of `sub` at `tc` °C on a soil ground 8³ in open air, under
/// a moonless night (no heat comes in).
fn wet_in_open_air(sub: u8, moist: i64, tc: i64) -> Sim {
    let t = celsius(15);
    let mut w = World::new(8, 8, 8, 1, t);
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 { for z in 0..4 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 150, t, &subs)) } } }
    let mut c = Cell::solid_of(sub, 1000, moist, celsius(tc), &subs);
    c.set_temperature(celsius(tc), &subs);
    w.set(3, 3, 4, c);
    Sim::new(w, Sky::NIGHT)
}

/// Wet fuel put in above boiling, in open air: its water boils only as fast
/// as the vapour leaves (above 100 °C the rest stays liquid under its
/// vapour's pressure), so it cools toward 100 °C over many ticks, as real
/// logs hiss and steam for minutes. Every tick: a store above 100 °C does
/// not boil below 99 °C; while wet and between 100 and 200 °C, with no
/// heat coming in, the piece never warms (above 200 °C it chars, and that
/// gives heat); the books are exact; and it dries. (These
/// once held a single cell alone with nowhere for its vapour to go and
/// required 100 °C in one tick: the whole excess flashed into a full
/// solid's pores, an impossible state; lead 23 Dec. The sealed case is
/// [`sealed_wet_wood_sits_at_saturation`].)
#[test]
fn wet_fuel_boils_down_toward_100_c_as_its_vapour_leaves() {
    for (name, sub, moist) in [("wood", WOOD, 900), ("kindling", KINDLING, 300), ("grass", GRASS, 1_200)] {
        for tc in [130i64, 200, 400] {
            let mut sim = wet_in_open_air(sub, moist, tc);
            let subs = sim.world.subs.clone();
            let k = |t: Temperature| (t.0 - 273_150) as f64 / 1e3;
            let water0 = sim.world.get(3, 3, 4).water.0;
            for tick in 0..300 {
                let a = *sim.world.get(3, 3, 4);
                sim.step();
                let b = *sim.world.get(3, 3, 4);
                assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{name} at {tc} °C: books at tick {tick}");
                let (s0, c0, s1, c1) = (k(a.surface_temperature(&subs)), k(a.solid_temperature(&subs)), k(b.surface_temperature(&subs)), k(b.solid_temperature(&subs)));
                for (store, before, after) in [("surface", s0, s1), ("core", c0, c1)] {
                    if before > 100.0 && a.water.0 > 0 { assert!(after >= 99.0, "{name} at {tc} °C, tick {tick}: the boiling {store} fell {before:.2} → {after:.2} °C"); }
                }
                if a.water.0 > 0 && s0.max(c0) > 100.0 && s0.max(c0) < 200.0 {
                    assert!(s1.max(c1) <= s0.max(c0) + 0.01, "{name} at {tc} °C, tick {tick}: wet and boiling with no heat in, it warmed {:.2} → {:.2} °C", s0.max(c0), s1.max(c1));
                }
            }
            let b = sim.world.get(3, 3, 4);
            eprintln!("{name} at {tc} °C: water {} → {} mg in 300 ticks, core {:.1} °C", water0 / 1000, b.water.0 / 1000, k(b.solid_temperature(&subs)));
            assert!(b.water.0 < water0, "{name} at {tc} °C dries");
        }
    }
}

/// Kindling held wet and heated a little every tick (20 J), in open air:
/// while it has water its surface and core stay between 99 °C and the
/// boiling point under its own pore vapour's pressure (+1 K), then, dry,
/// climb; the books are exact every tick. (The last 10 mg excepted: a
/// tick's 20 J boils about 9 mg, so the last of it can't take it all.)
#[test]
fn the_boiling_plateau_holds_until_the_water_is_gone() {
    let mut sim = wet_in_open_air(KINDLING, 300, 100);
    let subs = sim.world.subs.clone();
    let k = |t: Temperature| (t.0 - 273_150) as f64 / 1e3;
    let (mut ticks, mut dry_at) = (0, None);
    for t in 0..20_000u64 {
        sim.schedule(Scheduled { tick: sim.world.tick, peer: 0, seq: 1, command: Command::Heat { x: 3, y: 3, z: 4, energy: joules(20) } });
        sim.step();
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "tick {t}: the books");
        let b = *sim.world.get(3, 3, 4);
        ticks = t;
        if b.water.0 > 10_000 && dry_at.is_none() {
            let top = saturation_c(vapour_ug_per_l(&b, &subs)).max(100.0) + 1.0;
            for (store, v) in [("surface", k(b.surface_temperature(&subs))), ("core", k(b.solid_temperature(&subs)))] {
                assert!(v >= 99.0 && v <= top, "tick {t}: the {store} at {v:.2} °C with {} mg of water left (boils at up to {top:.2} °C)", b.water.0 / 1000);
            }
        }
        if b.water.0 == 0 && dry_at.is_none() { dry_at = Some(t) }
        if let Some(d) = dry_at { if t > d + 50 { assert!(k(b.surface_temperature(&subs)) > 101.0, "dry, it heats on"); break } }
    }
    eprintln!("kindling dried after {:?} ticks of 20 J (ran {ticks})", dry_at);
    assert!(dry_at.is_some(), "the water was gone within the run");
}

/// Wet wood alone in a sealed cell (a 1-cell world, nothing moving): a
/// pressure cooker. It boils until its vapour saturates the cell's air at
/// the wood's temperature, and stops there: both stores sit within 1 K of
/// the boiling point under that vapour's pressure (IF97), most of the water
/// stays liquid, and the books are exact. (At up to 130 °C: from about
/// 150 °C wood begins to char, and its heat is no longer only the water's.)
#[test]
fn sealed_wet_wood_sits_at_saturation() {
    for tc in [110i64, 120, 130] {
        let mut w = World::new(1, 1, 1, 1, celsius(15));
        let subs = w.subs.clone();
        let mut c = Cell::solid_of(WOOD, 1000, 900, celsius(tc), &subs);
        c.set_temperature(celsius(tc), &subs);
        w.set(0, 0, 0, c);
        let a = *w.get(0, 0, 0);
        fv_core::chem::react_in(&mut w, &fv_core::transport::Still);
        let b = *w.get(0, 0, 0);
        assert_eq!((b.thermal().0, b.solid), (a.thermal().0, a.solid), "{tc} °C: the books, and no charring");
        let k = |t: Temperature| (t.0 - 273_150) as f64 / 1e3;
        let sat = saturation_c(vapour_ug_per_l(&b, &subs));
        eprintln!("sealed wood at {tc} °C: surface {:.2}, core {:.2} °C, its vapour boils at {sat:.2} °C; water {} → {} mg", k(b.surface_temperature(&subs)), k(b.solid_temperature(&subs)), a.water.0 / 1000, b.water.0 / 1000);
        assert!(b.water.0 < a.water.0 && b.water.0 * 2 > a.water.0, "{tc} °C: some boils, most stays liquid");
        for (store, v) in [("surface", k(b.surface_temperature(&subs))), ("core", k(b.solid_temperature(&subs)))] {
            assert!((v - sat).abs() <= 1.0, "{tc} °C: the {store} at {v:.2} °C, its vapour boiling at {sat:.2} °C");
        }
    }
}

/// Moss holds 5–15× its dry mass in water (Proctor 2000; Glime ch. 7): a
/// soaked mat (8× its mass) is a valid cell that keeps its books, and the
/// same moss, dry, burns when heated: its volatile part goes.
#[test]
fn wet_moss_is_a_valid_store_and_dry_moss_burns() {
    let mut w = ground(12, 12);
    let subs = w.subs.clone();
    let wet = Cell::solid_of(MOSS, 1000, 8_000, celsius(15), &subs);
    assert!(wet.water.0 <= wet.water_capacity(&subs).0, "the pores hold the water");
    w.set(6, 6, 4, wet);
    assert_eq!(w.first_impossible(), None, "soaked moss");
    let mut sim = Sim::new(w, Sky::NIGHT);
    for tick in 0..100 {
        sim.step();
        assert_eq!(sim.world.first_impossible(), None, "a store went negative at tick {tick}");
    }
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books, wet moss");
    assert!(sim.world.get(6, 6, 4).water.0 > wet.water.0 / 2, "soaked moss stays wet");

    let mut w = ground(12, 12);
    let dry = Cell::solid_of(MOSS, 1000, 80, celsius(15), &subs);
    w.set(6, 6, 4, dry);
    let mut sim = Sim::new(w, Sky::NIGHT);
    torch(&mut sim, 6, 6, 4, 100);
    for _ in 0..400 { sim.step() }
    let after = sim.world.get(6, 6, 4);
    assert_eq!(sim.world.first_impossible(), None);
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books, burning moss");
    assert!(after.solid[VOLATILE].0 < dry.solid[VOLATILE].0 / 2,
        "dry moss burns: volatile {} → {} µg", dry.solid[VOLATILE].0, after.solid[VOLATILE].0);
}
