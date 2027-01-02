//! Bugs the soak found, each cut down to its smallest scenario. Each test
//! fails while its bug is there; the owning worker's fix makes it pass.
//! Never loosen, skip or delete one to get green (WO31's rule).
//! Details: fractured-valley-store research/soak-2026-12-22/repros/.

fn play(text: &str) {
    let sc = fv_soak::Scenario::parse(text).unwrap();
    if let Err(f) = fv_soak::run(&sc, &fv_soak::Opts::default()) { panic!("{f:#?}") }
}

/// WO25 (plants): a seedling planted at the box edge has an impossible stem
/// (negative skin energy) within three ticks. Found at 75ac075.
#[test]
fn edge_stem_impossible_after_plant() {
    play("scene ground 8 8 8 231290\nstep 1\nplant hi1 hi34 hazel\nstep 2\n");
}

/// The same bug as WO19 first saw it (an oak at (0, 12)), without the skip.
#[test]
fn edge_oak_impossible_before_any_skip() {
    play("scene ground 24 24 16 1\nstep 7\nplant lo0 lo12 oak\nstep 3\n");
}

/// WO24 bodies, with the engine's valley levels: a person walking in the
/// generated valley, and a flame held 2 ticks anywhere, then the energy
/// books are 145 J short 10 ticks later. Found at 75ac075 (seed 5).
#[test]
fn valley_walker_energy_gap_after_a_flame() {
    play("scene valley 8 650316\nbody hi24 hi0\nwalk lo18 hi0 walk\nstep 48\nheat lo0 hi26 -1 500 2\nstep 20\n");
}

/// WO25, the edge stem one step earlier: its surface at −109 °C while the
/// skin is still positive (fails the 173 K bound). Found by CI at 23994a8.
#[test]
fn edge_stem_surface_far_below_any_weather() {
    play("scene ground 8 8 8 1\nstep 1\nplant hi40 lo5 oak\ngrow 91\nstep 2\n");
}


/// WO24 again (same family): a person standing in the generated valley and
/// two edits elsewhere; 77 J short. Found by the guard soak at 90e7629.
#[test]
fn valley_standing_person_energy_gap_after_edits() {
    play("scene valley 8 610563\nput hi39 hi1 3 1x1x1 water:20000 15\nstep 8\nbody hi1 hi14\nput hi25 hi32 -1 4x3x1 solid:9 15\nstep 12\n");
}

/// WO25 (with fire): a week's growth skipped while grass burns leaves the
/// grass at ~3 500 °C one tick later. Found by the guard soak at d9d6626.
#[test]
fn grow_on_burning_grass_overheats() {
    play("scene ground 8 8 8 1\nneed burning > 0\ngrow 1\nheat lo3 lo3 0 400 200\ngrow 7\nstep 1\n");
}

/// WO25 (bug 4's family): a day's growth skipped after grass burns out
/// leaves its char-only cell's surface at −131 °C. Guard soak at c3696e6.
#[test]
fn grow_on_burnt_grass_cold_surface() {
    play("scene ground 8 24 8 51077\nneed burning > 0\nheat hi2 hi10 0 500 50\nstep 199\ngrow 1\nstep 3\n");
}

/// Engine (lead ruled 22:06: Heat becomes a ~1 500 K flame source): the ignite tool's fixed joules a tick heat a
/// seedling's 0.16 g leaf cell to 3 289 °C, past any flame. Guard soak.
#[test]
fn ignite_tool_overheats_a_leaf() {
    play("scene ground 8 8 8 1\nneed lit > 0\nplant lo1 lo8 birch\nheat hi15 lo16 0 400 15\n");
}

fn place(case: &str) {
    if let Err(e) = fv_soak::meta::check_placement(&fv_soak::meta::Placement::parse(case).unwrap()) { panic!("{e}") }
}

/// Engine (its own find, generalised by the metamorphic check): a 1 g
/// wood piece present from tick 0 gets no sun (stays 15.0 °C), placed at
/// tick 2 it is at 412 °C two ticks later. At c64448e.
#[test]
fn meta_tick0_piece_gets_no_sun() {
    place("meta-place 24 1 0 12 4 5 2 60 1000");
}

/// Engine: a 100 mg stone chip placed in the afternoon sun is at
/// ~4 300 °C one tick later (sunlight on a 10 cm face is ~10 W). At c64448e.
#[test]
fn meta_small_piece_overheats_in_sun() {
    place("meta-place 16 904142 3 6 4 1 1 60 100");
}

/// Engine (flash of superheated pore water; the lead asked to keep it, as
/// fire next to wet wood can reach it in play): one wet wood cell put in
/// at 150 °C has its gas at −273.1 °C four ticks later. At 89badc9.
#[test]
fn wet_wood_above_boiling_freezes_its_gas() {
    play("scene ground 8 8 8 1\nput lo3 lo3 -1 1x1x1 solid:5 150\nstep 4\n");
}

/// WO25 (bug 4's family): a day's growth skipped straight after a 3 s
/// flame on grass leaves liquid water at ~990 °C in it, above water's
/// critical point. At f80ec85.
#[test]
fn grow_on_burning_grass_superheats_water() {
    play("scene ground 8 8 8 1\nneed burning > 0\nheat lo3 lo3 0 500 60\ngrow 1\n");
}

/// Engine (the flash, bug 3's family): stone put in at 150 °C flashes its
/// 2 ‰ pore water to 5.3 g of vapour held in 10 ml of pores. At f80ec85.
#[test]
fn hot_stone_traps_its_flashed_vapour() {
    play("scene ground 8 8 8 1\nstep 1\nput hi22 hi9 3 1x1x1 solid:1 150\nstep 1\n");
}

/// Bug 11, until the engine had ice: ground placed at −20 °C kept liquid
/// water at −20 °C. At f80ec85.
#[test]
fn water_below_freezing_stays_liquid() {
    play("scene ground 8 8 8 1\nput lo3 lo3 1 1x1x1 solid:3 -20\nstep 1\n");
}

/// The same reached by plain winter grass, since skipped days bring the ground
/// to the season (0168021): left at 0.5 °C, it's below freezing 4 s later.
#[test]
fn winter_grass_holds_water_below_freezing() {
    play("scene ground 8 8 8 1\ngrow 91\ngrow 91\nrot 7862400\ngrow 91\nstep 86\n");
}

/// Engine (falling pieces): a bonded 2×2×3 iron block placed in the air
/// falls; where it lands, a cell with no pore space keeps 1.2 g of air
/// (a whole cell's). Stone too; one cell or brick doesn't. At 795d825.
#[test]
fn landed_block_keeps_air_in_no_pore_space() {
    play("scene ground 8 8 16 1\nneed bodies.pieces > 0\nput lo1 hi1 3 2x2x3 solid:8 40\nstep 30\n");
}

/// Engine (evaporation, the flash family): wet leaves buried at 99 °C
/// have their gas at −102 °C 67 ticks later; at 40 °C they don't. At 795d825.
#[test]
fn wet_leaves_near_boiling_freeze_their_gas() {
    play("scene ground 8 16 8 1\nput lo1 lo8 -2 3x4x1 solid:4 99\nstep 67\n");
}

/// Engine (evaporation; WO25 traced it, 04:52): a hot air pocket dug under the grass, 20
/// ticks, a year's growth: the tiny grass cell left in the pocket has its
/// surface at −251 °C the next tick. Host p2 seed 5000057; at fe43301+6d1a80b.
#[test]
fn year_of_growth_over_a_hot_pocket_freezes_grass() {
    play("scene ground 8 8 8 1\nput lo1 hi1 -1 1x1x1 air 99\nheat lo2 lo38 2 250 20\ngrow 365\nstep 1\n");
}

/// Engine (after 8be3006's small-fuel cap), WO25 copied: a birch seedling at
/// the x = 0 edge, lit 5 ticks by the ignite tool (250 J): 14 ticks later its
/// stem's surface is at −101 °C. Mid-box it's fine. Guard seed 1000183.
#[test]
fn lit_edge_seedling_stem_goes_far_below_freezing() {
    play("scene ground 8 8 8 1\nneed lit > 0\ngrow 91\ngrow 91\nplant hi30 hi1 birch\nheat lo0 hi1 0 250 5\nstep 14\n");
}

/// Engine (exchange overshoot on a tiny lit leaf; the lead groups it with
/// 14, 15 and the hot remnants): soak seed 20 at 39f4d0f had an 83 mg lit
/// LEAVES cell's surface at −158 °C, and at d333b0a the same cell at 3 420 °C.
/// That leaf, and one a quarter of its size, damp and dry, lit in the open at
/// 15 °C. (Not 200 mg: that dips to −15 °C as it burns, bug 65.) Both halves
/// of the cure (`6d4a832`) show here: without the held flame's limit a surface
/// reaches 20 900 °C, and without the shrinking leaf's core keeping its
/// temperature the 20 mg one's core falls to −4 600 °C. (The soak's own scene,
/// `lit_tiny_leaf_cell_overshoots`, stood here until plants grew differently
/// and it passed with the cure undone.)
#[test]
fn lit_scraps_of_leaf_keep_to_real_temperatures() {
    use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::*, units::*, world::World};
    let t = celsius(15);
    for mg in [20, 83, 87] { for damp in [0, 84] { for joules_a_tick in [50, 250] {
        let mut w = World::new(8, 8, 16, 1, t);
        let subs = w.subs.clone();
        for y in 0..8 { for x in 0..8 { for z in 0..4 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 150, t, &subs)) } } }
        let mut c = Cell::air(t, &subs);
        c.substance = LEAVES;
        // (Its own make-up when found: 63, 20 and 4 mg of its 87.)
        c.solid = [Mass(mg * 1_000 * 63 / 87), Mass(mg * 1_000 * 20 / 87), Mass(mg * 1_000 * 4 / 87)];
        c.water = Mass(mg * damp);
        c.set_temperature(t, &subs);
        w.set(4, 4, 6, c);
        let mut sim = Sim::new(w, Sky::afternoon());
        let (mut low, mut high, mut core) = (f64::MAX, f64::MIN, (f64::MAX, f64::MIN));
        for tick in 0..200 {
            if tick < 6 { sim.schedule(fv_core::sim::Scheduled { tick, peer: 0, seq: 0, command: fv_core::sim::Command::Heat { x: 4, y: 4, z: 6, energy: joules(joules_a_tick) } }) }
            sim.step();
            let c = sim.world.get(4, 4, 6);
            if c.substance != LEAVES || c.solid_mass().0 == 0 { break }
            let v = c.surface_temperature(&subs).celsius_f64();
            (low, high) = (low.min(v), high.max(v));
            if c.core_capacity(&subs).0 > 0 { let v = c.solid_temperature(&subs).celsius_f64(); core = (core.0.min(v), core.1.max(v)) }
        }
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books");
        eprintln!("{mg} mg, {damp} ‰ water, {joules_a_tick} J a tick: its surface from {low:.0} to {high:.0} °C, its core from {:.0} to {:.0}", core.0, core.1);
        assert!(low > 0.0 && high < 1_500.0, "{mg} mg of leaf, {damp} ‰ water, {joules_a_tick} J a tick: its surface ranged from {low:.0} to {high:.0} °C");
        assert!(core.0 > 0.0 && core.1 < 1_500.0, "{mg} mg of leaf, {damp} ‰ water, {joules_a_tick} J a tick: its core ranged from {:.0} to {:.0} °C", core.0, core.1);
    } } }
}

/// Engine (falling pieces): a leaf block placed in the air by a campfire
/// falls carrying an air cell whose solid store is −72 µJ (it should be 0).
/// Guard seed 1000280 at dc2fe0a; shrunk to 13 actions, 22 ticks.
#[test]
fn falling_air_cell_keeps_a_negative_remainder() {
    play(r#"
fv-soak 1
scene campfire 16 16 556689
need bodies.pieces > 0
wind -784 791
step 4
plant lo0 lo0 oak
step 2
plant lo38 lo27 birch
rot 3600
plant lo20 lo0 hazel
step 3
step 1
put hi3 hi40 -1 1x4x1 air 15
step 1
put hi0 hi17 3 3x3x1 solid:4 15
step 13
"#);
}

/// Engine (evaporation, bug 13's family): a year-old meadow in a breeze is
/// lit for a second; two and a half seconds later a char cell holds a trace of
/// liquid water above its critical point. Guard seed 1000315 at 51ce878.
#[test]
fn glowing_char_keeps_liquid_water() {
    play("scene ground 16 16 8 680413\nneed burning > 0\nwind 639 -2149\ngrow 91\ngrow 91\ngrow 91\ngrow 91\nstep 12\nheat hi11 lo14 0 500 20\nstep 80\n");
}

/// Engine, bug 14's cause (evaporation draining a tiny cell's surface), with
/// no fire: a 6.6 mg leaf cell holding 5.9 mg of water is at −260 °C three
/// ticks after a growth skip. Host p2 seed 5000159 at 51ce878. (Bug 14's own
/// repro stopped reaching the fault at d333b0a.)
#[test]
fn tiny_wet_leaf_freezes_itself() {
    play(r#"
fv-soak 1
scene ground 16 32 8 858621
heat lo0 lo0 1 500 5
step 4
grow 30
step 2
grow 7
step 2
grow 91
step 5
step 4
step 3
plant hi1 hi24 birch
step 4
grow 91
grow 91
grow 91
step 3
"#);
}

/// Engine (airflow between a valley's coarse and fine levels): a 3 s fire in
/// the generated valley, then the wind rises to 2.5 m/s; ~30 ticks later real
/// open-air cells are nearly empty (under 0.05 g/l, at 15 °C). Host p2 seed
/// 5000184 (there down to 12 µg a cell). A dense box doesn't do it. Passes since
/// 28 Dec; the fault is still there (`valley_air_vanishes_beside_a_heater_in_a_wind`).
#[test]
fn valley_air_vanishes_when_wind_rises_on_a_fire() {
    play("scene valley 8 47791\nheat lo3 lo13 1 500 60\nstep 5\nwind -375 -2512\nstep 40\n");
}

/// The same with no fire: three stones laid at air temperature (15 °C) under
/// the default afternoon sun, then the wind rises; ~45 ticks later real
/// open-air cells are under 0.05 g/l. This small case doesn't happen with the
/// sun off, with nothing placed, or without the change of wind; bigger builds
/// lose air with the sun off too.
#[test]
fn valley_air_vanishes_when_wind_rises_with_no_fire() {
    play("scene valley 8 47791\nput lo8 lo8 0 4x4x1 solid:1 15\nput lo20 lo12 0 4x4x1 solid:1 15\nput lo30 lo30 0 4x4x1 solid:1 15\nstep 60\nwind -375 -2512\nstep 55\n");
}

/// Bug 14 again, straight on the engine, so no change to the plants can hide
/// it (9369e1f moved the test above off the fault): a 66 mg wet grass tuft
/// in a one-cell 49 °C air pocket has its surface far below any weather one
/// tick later. WO25's repro; the bound is the soak's own.
#[test]
fn wet_tuft_in_a_hot_pocket_freezes_itself() {
    use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::*, units::*, world::World};
    let t = celsius(15);
    let mut w = World::new(8, 8, 8, 1, t);
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 { for z in 0..4 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 150, t, &subs)) } } }
    // The pocket: one air cell inside the soil, at 49 °C, holding the tuft.
    let hot = Temperature(celsius(49).0 + 100);
    let mut c = Cell::air(hot, &subs);
    c.substance = GRASS;
    c.solid = [Mass(50142), Mass(13191), Mass(2652)];
    c.water = Mass(27892);
    c.set_temperature(hot, &subs);
    w.set(3, 3, 3, c);
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.step();
    let after = *sim.world.get(3, 3, 3);
    let ts = after.surface_temperature(&subs);
    assert!(ts.0 >= fv_soak::bounds::T_MIN_MK, "surface {:.1} °C one tick after a 49 °C start: {after:?}", ts.celsius_f64());
}

/// Bug 14's cause in a quenched ember (guard seed 1000488 at 6117301): grass
/// burnt to char, holding 57 mg of water, 68 °C. In one tick it evaporates
/// far more than its surface has the heat for, and reads about −200 °C. In
/// the soak's fire the steam condenses back, so it swings between −112 and
/// +68 °C from tick to tick. Straight on the engine: no plants, no flame.
#[test]
fn wet_char_freezes_itself() {
    use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::*, units::*, world::World};
    let t = celsius(15);
    let mut w = World::new(8, 8, 8, 1, t);
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 { for z in 0..4 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 150, t, &subs)) } } }
    let mut c = Cell::air(celsius(68), &subs);
    c.substance = GRASS;
    c.solid = [Mass(0), Mass(250_437), Mass(50_085)];
    c.water = Mass(56_516);
    c.set_temperature(celsius(68), &subs);
    w.set(3, 3, 4, c);
    let mut sim = Sim::new(w, Sky::afternoon());
    for tick in 1..=5 {
        sim.step();
        let after = *sim.world.get(3, 3, 4);
        let ts = after.surface_temperature(&subs);
        assert!(ts.0 >= fv_soak::bounds::T_MIN_MK, "surface {:.1} °C at tick {tick} from 68 °C: {after:?}", ts.celsius_f64());
    }
}

/// Bug 20 (engine): a small fuel cell has no surface at all.
/// `Cell::inner_surface_mm2` rounds the solid's volume down to whole
/// millilitres, so grass under ~1.25 g a cell (leaves under ~1 g) has an area
/// of 0: it trades no heat with the air by contact, nor its core with its
/// surface; heavier cells jump in steps of a whole millilitre. The area is
/// σ × the solid's volume, so it should follow the mass; 5 % is allowed.
/// Found tracing bug 18 (a blade's core at 375 °C under an 8 °C surface).
#[test]
fn small_tufts_have_no_surface() {
    use fv_core::{cell::Cell, substance::*, units::*, world::World};
    let subs = World::new(8, 8, 8, 1, celsius(15)).subs.clone();
    for sub in [GRASS, LEAVES, KINDLING] {
        let s = &subs[sub as usize];
        let cell = |permille: i64| {
            let mut c = Cell::air(celsius(15), &subs);
            c.substance = sub;
            c.solid = core::array::from_fn(|i| Mass(s.full_mass.0 * s.composition[i] / 1_000 * permille / 1_000));
            c.inner_surface_mm2(&subs)
        };
        let full = cell(1_000);
        for permille in [50, 100, 240, 500, 990] {
            let (got, want) = (cell(permille), full * permille / 1_000);
            assert!((got - want).abs() * 20 <= want, "{} at {permille} permille of its full mass: {got} mm² of surface, not about {want}", s.name);
        }
    }
}

/// A burning cell on soil, alone, on the engine only: `sub` with `solid` µg
/// and `water` µg at 15 °C, lit, its flame front at `front`. The coldest its
/// surface and core get in 40 ticks, °C.
fn coldest_while_burning(sub: u8, solid: [i64; 3], water: i64, front: u16) -> (f64, f64) {
    use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::*, units::*, world::World};
    let t = celsius(15);
    let mut w = World::new(8, 8, 8, 1, t);
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 { for z in 0..4 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 150, t, &subs)) } } }
    let mut c = Cell::air(t, &subs);
    c.substance = sub;
    c.solid = solid.map(Mass);
    c.water = Mass(water);
    c.set_temperature(t, &subs);
    c.lit = true;
    c.front = front;
    w.set(3, 3, 4, c);
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut low = (f64::MAX, f64::MAX);
    for _ in 0..40 {
        sim.step();
        let c = *sim.world.get(3, 3, 4);
        low = (low.0.min(c.surface_temperature(&subs).celsius_f64()), low.1.min(c.solid_temperature(&subs).celsius_f64()));
    }
    low
}

/// Bug 15 again (guard seed 1000183, still failing at 146e3e8): a burning
/// birch stem of 0.4 g loses ~10 °C a tick to the gas it gives off, while the
/// air round it is at 90 °C, and passes −100 °C.
#[test]
fn burning_stem_freezes_itself() {
    let (surface, core) = coldest_while_burning(fv_core::substance::KINDLING, [400_000, 90_000, 10_000], 50_000, 52_298);
    assert!(surface >= -100.0 && core >= -100.0, "burning kindling: surface down to {surface:.1} °C, core to {core:.1} °C");
}

/// Bug 20 in a fire (guard seed 1000568 at 146e3e8): a burning grass tuft of
/// 0.9 g has no surface area, so nothing warms its core while the gas it
/// gives off takes heat away: the core ends below freezing.
#[test]
fn burning_tuft_core_freezes() {
    let (surface, core) = coldest_while_burning(fv_core::substance::GRASS, [660_000, 217_000, 43_000], 0, 65_535);
    assert!(surface >= 0.0 && core >= 0.0, "burning grass: surface down to {surface:.1} °C, core to {core:.1} °C");
}

/// Bug 12 again (guard seed 1000720 at 146e3e8): a falling iron block three
/// cells thick lands and its centre cell, iron on every side, keeps a whole
/// cell's air (1.2 g in 0 ml). Blocks two cells thick are right since 676baff.
#[test]
fn thick_landed_block_keeps_air_inside() {
    play("scene ground 16 16 16 1\nput lo6 lo6 2 3x3x3 solid:8 5\nstep 20\n");
}

/// Bug 12 again (soak CI seed 4500020 at a2891cf): ore two cells thick lands
/// on grass and a cell in its bottom layer keeps a whole cell's air in 10 ml,
/// though the grass right under it has room (996 ml).
#[test]
fn block_landed_on_grass_keeps_air_inside() {
    play("scene ground 8 8 16 1\nput hi1 lo1 3 4x3x2 solid:9 900\nstep 15\n");
}

/// Bug 17 again (guard seed 1000772 at da2ca79): a falling tree carries air
/// cells that store heat as if they had a solid. One gains 0.02 J a tick,
/// then goes to -0.28 J. The scene above stopped reaching this at 146e3e8,
/// which didn't change how pieces hold heat.
#[test]
fn falling_tree_air_cell_loses_heat_it_never_had() {
    play(r#"
fv-soak 1
scene campfire 16 16 543866
rot 7862400
grow 91
rot 7862400
plant lo34 hi7 spruce
plant lo1 hi25 birch
step 4
rot 604800
grow 91
step 4
plant lo2 lo0 spruce
step 2
step 2
put hi0 lo1 1 1x2x2 air 5
step 3
grow 91
grow 1
grow 30
plant hi37 hi0 spruce
step 2
grow 91
step 4
step 2
"#);
}

/// Bug 18 again (guard seed 1000511), now that the scene above has stopped
/// reaching it: dew lands on a burnt blade whose surface is at 8 °C and whose
/// core is stuck at 375 °C (bug 20: no surface area, so no heat passes).
#[test]
fn dew_on_a_blade_with_a_hot_core() {
    play(r#"
fv-soak 1
scene ground 8 8 8 920559
step 1
grow 91
grow 1
heat lo35 lo14 1 500 15
step 1
grow 1
step 3
grow 1
step 1
wind 215 -2068
step 5
grow 91
grow 91
step 4
grow 30
heat lo21 lo20 2 500 20
grow 1
step 20
step 3
grow 91
grow 91
step 4
step 1
step 20
step 3
grow 91
step 60
heat lo10 hi0 0 400 20
heat hi1 hi20 0 400 60
"#);
}

/// Bug 19, still open after fdc11a4 (soak seed 48): eight things built in a
/// valley, then the wind goes to 5 m/s. The air drains far more slowly than
/// it did, but it still goes: under 85 % of its background ~20 ticks after
/// the change, and to 0.001 g/l by tick 140 (`--example drift`).
#[test]
fn builds_still_lose_air_after_the_wind_changes() {
    play(r#"
fv-soak 1
scene valley 8 86189
put lo54 lo51 0 1x1x5 solid:1 15
put lo13 lo39 0 2x4x1 solid:1 30
put lo44 lo36 0 3x4x1 solid:1 30
step 7
put lo23 lo55 0 2x5x1 solid:6 15
step 1
put lo69 lo40 0 1x1x3 solid:6 15
put lo72 lo41 0 2x6x1 solid:2 15
put lo11 lo53 0 6x5x1 solid:1 30
put lo35 lo8 0 1x1x3 solid:1 15
step 1
step 20
wind 3007 -3981
step 62
wind 3345 -553
step 61
"#);
}

/// Bug 25 (host p2 seed 5000808): one stone slab laid in a generated valley,
/// no wind and no fire. A grass cell under it, walled by soil on two sides,
/// loses nine tenths of its air in 40 ticks and never gets it back; its water
/// evaporates into the thin air and freezes. In a plain box it doesn't.
#[test]
fn covered_grass_loses_its_air() {
    play("scene valley 8 206854\nput lo24 lo35 0 6x6x1 solid:1 30\nstep 110\n");
}

/// Bug 17, still open after afd313f: a wood cell and a twig cell holding only
/// 1 µg of ash fall as one piece, and in a tick or two the speck's core is
/// below no heat at all. WO25 wrote this down on 22 Dec as an
/// ignored test (fv-plants stand.rs); found by the CI audit.
#[test]
fn falling_speck_goes_below_no_heat() {
    use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::*, units::*, world::World};
    let t = celsius(12);
    let mut w = World::new(8, 8, 12, 1, t);
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 { w.set(x, y, 0, Cell::solid_of(STONE, 1_000, 2, t, &subs)) } }
    let mut wood = Cell::solid_of(WOOD, 1_000, 120, t, &subs);
    wood.bonds = fv_core::cell::BOND_X;
    let mut speck = Cell::air(t, &subs);
    speck.substance = KINDLING;
    speck.solid = [Mass(0), Mass(0), Mass(1)];
    speck.set_temperature(t, &subs);
    w.set(3, 4, 8, wood);
    w.set(4, 4, 8, speck);
    let mut sim = Sim::new(w, Sky::afternoon());
    for tick in 1..=60 {
        sim.step();
        assert!(sim.first_impossible().is_none(), "tick {tick}: {:?}", sim.first_impossible());
    }
}

/// Bug 26 (WO24's plank, then `fv-soak loads`): a table of rotten wood breaks
/// under 256 kN on its top and stands under 512 kN. The structure check takes
/// a piece that sags over 1 cm for a loose mechanism and breaks nothing in it.
#[test]
fn heavier_load_leaves_a_rotten_table_standing() {
    use fv_soak::loads::*;
    let f = Frame { shape: Shape::Table, substance: fv_core::substance::WOOD, span: 10, wide: 1, thick: 1, height: 4, sound: 300, at: [5, 0] };
    assert_eq!(check(&f), Ok(Outcome::BreaksFrom(256)));
}

/// Bug 27 (guard seed 1001803): a loose tuft of grass falls into a pool. As it
/// lands, the water's heat goes all to the tuft's core and none to its
/// surface, which for grass is nearly all of it: core about 7,000 °C, surface
/// near no heat at all. Together they hold the right heat.
/// Leaves do the same (host p6 seed 6100106), and there the heat then leaves as
/// gas at 3,800 °C.
fn landing_in_water_keeps_its_heat_spread(sub: u8) {
    use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::*, units::*, world::World};
    let t = celsius(15);
    let mut w = World::new(8, 8, 12, 1, t);
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 { for z in 0..3 { w.set(x, y, z, Cell::solid_of(STONE, 1_000, 2, t, &subs)) } } }
    let mut pool = Cell::air(t, &subs);
    pool.gas = Default::default();
    pool.energy = Energy(0);
    pool.water = Mass(1_000_000_000);
    pool.set_temperature(t, &subs);
    for (x, y) in [(3, 3), (4, 3), (3, 4), (4, 4)] { w.set(x, y, 2, pool) }
    let mut tuft = Cell::solid_of(sub, 1_000, 100, t, &subs);
    w.set(3, 4, 6, tuft);
    tuft.bonds = fv_core::cell::BOND_Y;
    w.set(3, 3, 6, tuft);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let mut landed = false;
    for tick in 1..=60 {
        sim.step();
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        let c = sim.world.get(3, 3, 2);
        if c.substance != sub { continue }
        landed = true;
        let (core, skin) = (c.solid_temperature(&sim.world.subs), c.surface_temperature(&sim.world.subs));
        assert!((core.0 - t.0).abs() < 20_000 && (skin.0 - t.0).abs() < 20_000, "tick {tick}: core {} K, surface {} K, water {} g", core.0 / 1_000, skin.0 / 1_000, c.water.0 / 1_000_000);
    }
    assert!(landed, "the tuft fell into the pool");
}

#[test]
fn grass_landing_in_water_keeps_its_heat_spread() { landing_in_water_keeps_its_heat_spread(fv_core::substance::GRASS) }

#[test]
fn leaves_landing_in_water_keep_their_heat_spread() { landing_in_water_keeps_its_heat_spread(fv_core::substance::LEAVES) }

/// Bug 28 (host p2 seed 5001664): a wisp of grass falling through still air
/// lands with about a litre of air it carried down, and pushes it into the
/// open cell beside it: twice the air there for a tick, gone in about ten.
#[test]
fn a_falling_wisp_brings_no_air_down_with_it() {
    use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::*, units::*, world::World};
    let t = celsius(15);
    let mut w = World::new(8, 8, 12, 1, t);
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 { w.set(x, y, 0, Cell::solid_of(STONE, 1_000, 2, t, &subs)) } }
    let mut wisp = Cell::solid_of(GRASS, 10, 100, t, &subs);
    w.set(3, 4, 6, wisp);
    wisp.bonds = fv_core::cell::BOND_Y;
    w.set(3, 3, 6, wisp);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let still = sim.world.get(0, 0, 8).gas_mass().0;
    let mut landed = false;
    for tick in 1..=60 {
        sim.step();
        landed |= sim.world.get(3, 3, 1).substance == GRASS;
        for z in 1..12 { for y in 0..8 { for x in 0..8 {
            let c = sim.world.get(x, y, z);
            let pct = c.gas_mass().0 * 100 / still;
            assert!(c.substance != NONE || (85..=115).contains(&pct), "tick {tick}: the air at {:?} is at {pct} % (landed: {landed})", [x, y, z]);
        }}}
    }
    assert!(landed, "the wisp fell to the floor");
}

/// Bug 12 with stone (guard seed 1001372, long hidden under bug 10's line): a
/// block two cells thick lands and a cell in it keeps a whole cell's air in
/// 10 ml of pores.
#[test]
fn landed_stone_keeps_air_inside() {
    play("scene ground 8 8 16 1\nput lo0 hi5 3 4x3x2 solid:1 5\nstep 25\n");
}

/// Bug 10, what cf3fd75 leaves open (guard seed 1001105): stone put in at
/// 900 °C, past water's critical point, turns all its pore water to steam at
/// once, 530 g a litre.
#[test]
fn stone_past_the_critical_point_flashes_its_pore_water() {
    play("scene ground 8 8 8 1\nstep 1\nput lo4 lo4 3 1x1x1 solid:1 900\nstep 1\n");
}

/// Bug 30 (host p2 seed 5002240, long hidden under bug 19's line): a sealed
/// room whose air starts 15 °C warmer than its walls loses its air. With wooden
/// or soil walls 89 g becomes 4 g in 30 s and 1 g in 75 s, out through the
/// walls; a room at one temperature, or with one open cell, keeps it. Stone
/// walls hold it in, but its pressure never evens out. The shell is bonded:
/// as first filed it was loose, and its roof fell in (engine worker, 24 Dec).
fn a_warm_room_evens_out(sub: u8) {
    use fv_core::{cell::*, rad::Sky, sim::Sim, substance::*, units::*, world::World};
    let (t, warm) = (celsius(15), celsius(30));
    let mut w = World::new(16, 16, 14, 1, t);
    let subs = w.subs.clone();
    for y in 0..16 { for x in 0..16 { w.set(x, y, 0, Cell::solid_of(STONE, 1_000, 2, t, &subs)) } }
    let inside = |x: usize, y: usize, z: usize| (2..5).contains(&z) && (5..10).contains(&y) && (5..10).contains(&x);
    let shell = |x: usize, y: usize, z: usize| (1..6).contains(&z) && (4..11).contains(&y) && (4..11).contains(&x) && !inside(x, y, z);
    for z in 1..6 { for y in 4..11 { for x in 4..11 {
        let mut c = if inside(x, y, z) { Cell::air(warm, &subs) } else { Cell::solid_of(sub, 1_000, 2, t, &subs) };
        if shell(x, y, z) {
            if shell(x + 1, y, z) { c.bonds |= BOND_X }
            if shell(x, y + 1, z) { c.bonds |= BOND_Y }
            if shell(x, y, z + 1) { c.bonds |= BOND_Z }
        }
        w.set(x, y, z, c);
    }}}
    let mut sim = Sim::new(w, Sky::NIGHT);
    for _ in 0..600 { sim.step(); }
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books");
    let mut air = Vec::new();
    for z in 1..6 { for y in 4..11 { for x in 4..11 {
        let c = sim.world.get(x, y, z);
        assert_eq!(c.substance != NONE, shell(x, y, z), "the room itself must stand: [{x}, {y}, {z}]");
        if inside(x, y, z) { air.push((c.gas_mass().0 / 1_000, c.gas_temperature().celsius_f64().round() as i64, [x, y, z])) }
    }}}
    let (least, most) = (*air.iter().min().unwrap(), *air.iter().max().unwrap());
    let total = air.iter().map(|a| a.0).sum::<i64>();
    let mean = total / air.len() as i64;
    assert!(total >= 80_000, "30 s on: {total} mg of air left of 89,000 or so");
    assert!(least.0 * 100 >= mean * 85 && most.0 * 100 <= mean * 115, "30 s on: least {least:?}, most {most:?} (mg, °C, where), mean {mean} mg");
}

#[test]
fn a_warm_stone_room_keeps_its_air_even() { a_warm_room_evens_out(fv_core::substance::STONE) }

#[test]
fn a_warm_wooden_room_keeps_its_air_even() { a_warm_room_evens_out(fv_core::substance::WOOD) }

#[test]
fn a_warm_earth_room_keeps_its_air_even() { a_warm_room_evens_out(fv_core::substance::SOIL) }

/// Bug 30 underground: a pocket of air at 30 °C under the turf loses four
/// fifths of its air in 75 s and stays so. At 15 °C it is fine.
#[test]
fn a_warm_burrow_keeps_its_air() {
    play("scene ground 16 16 8 1\nput lo5 lo5 -2 4x3x1 air 30\nstep 300\n");
}

/// Bug 31 (WO22, 24 Dec): a generated world with no levels can be saved, but
/// loading it panics: the bytes are shorter than what the loader reads.
#[test]
fn a_generated_world_without_levels_saves_and_loads() {
    use fv_core::{checkpoint, gen::{Edits, Generator, Params as GenParams}, rad::Sky, sim::Sim};
    let g = Generator::new(7, GenParams::default());
    let w = g.pool(Edits::new(), [(g.params().valley_x / 8) as i32, 20, 0], [6, 6, 8], (g.params().floor_z / 8) as i32);
    let sim = Sim::new(w, Sky::afternoon());
    let back = checkpoint::import(&checkpoint::export(&sim));
    assert_eq!(back.hash(), sim.hash());
}

/// Bug 32 (host p4 seed 7100173): a fallen block of soil never comes to rest.
/// It settles, lifts off and settles again, and each time it lands the cell in
/// its middle keeps more air: 0.5 g at first, 4.9 g after 200 ticks. (It rests since a fall
/// gives no more motion than it paid for, bug 89.)
#[test]
fn a_block_that_keeps_landing_packs_in_air() {
    play(r#"
fv-soak 1
scene campfire 24 16 294587
step 1
put lo1 hi0 2 3x2x3 solid:2 15
put lo0 hi1 1 4x1x3 solid:9 15
step 1
grow 7
body lo2 lo22
heat hi0 hi1 0 500 200
"#);
}

/// Bug 19 (host p2 seed 5002324), with no wind, heat or building: plant one
/// birch and wait. The air round it drifts for 71 ticks while only two bricks
/// are simulated finely; on the tick when 46 more turn fine it drops from
/// 92 % to 75 % of normal, and it takes half a second to recover.
#[test]
fn air_stays_level_when_a_planted_birch_wakes_the_valley() {
    play(r#"
fv-soak 1
scene valley 16 944141
plant hi32 lo1 birch
step 145
"#);
    // Its drop is only just past the limit (84 to 75 %, as other fixes move the
    // light and air about), so a second valley, far past it: 197 % on the 14th tick.
    play("scene valley 16 523118\nplant lo130 lo143 birch\nstep 40\n");
}

/// Bug 33 (24 Dec, found checking bug 27): a piece of wood worn down to a
/// twentieth of a full cell, dry and left alone at 15 °C in the dark, has a
/// surface that jumps between about −48 and 85 °C. Below 5 % solid a cell
/// counts as airy, and its surface layer is then 0.1 % of its heat capacity
/// (10 % just above that), so each ray of heat that lands or leaves moves it
/// by tens of degrees. Stone, soil, brick and iron do it too.
#[test]
fn thin_wood_keeps_a_steady_surface() {
    use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::*, units::*, world::World};
    let t = celsius(15);
    let mut w = World::new(8, 8, 14, 1, t);
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 { w.set(x, y, 0, Cell::solid_of(STONE, 1_000, 2, t, &subs)) } }
    w.set(3, 3, 1, Cell::solid_of(WOOD, 50, 0, t, &subs));
    let mut sim = Sim::new(w, Sky::NIGHT);
    let (mut low, mut high) = (15.0f64, 15.0f64);
    for _ in 0..600 {
        sim.step();
        let c = sim.world.get(3, 3, 1);
        assert_eq!(c.substance, WOOD, "it stays put");
        let v = c.surface_temperature(&subs).celsius_f64();
        (low, high) = (low.min(v), high.max(v));
    }
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books");
    assert!(low > -5.0 && high < 25.0, "in 30 s its surface ranged from {low:.1} to {high:.1} °C");
}

/// A thin piece of `sub` at `share` ‰ of its cell on stone ground at 15 °C
/// under `sky` for 30 s: (surface, core) °C at the end, books checked.
fn thin_piece_after_30_s(sub: u8, share: i64, sky: fv_core::rad::Sky) -> (f64, f64) {
    use fv_core::{cell::Cell, sim::Sim, substance::*, units::*, world::World};
    let t = celsius(15);
    let mut w = World::new(8, 8, 14, 1, t);
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 { w.set(x, y, 0, Cell::solid_of(STONE, 1_000, 2, t, &subs)) } }
    w.set(3, 3, 1, Cell::solid_of(sub, share, 0, t, &subs));
    let mut sim = Sim::new(w, sky);
    for _ in 0..600 { sim.step() }
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books");
    let c = sim.world.get(3, 3, 1);
    assert_eq!(c.substance, sub, "it stays put");
    (c.surface_temperature(&subs).celsius_f64(), c.solid_temperature(&subs).celsius_f64())
}

/// An 800 W/m² sun from straight overhead.
fn overhead_sun() -> fv_core::rad::Sky { fv_core::rad::Sky { sun_w_m2: 800, sun_dir: [0, 0, -65_536], sky_w_m2: 0, ..fv_core::rad::Sky::NIGHT } }

/// Bug 33's fix across the line where a dense solid starts to let air
/// through (5 % of the cell): a thin piece of wood, stone or iron, at 1, 3,
/// 4.9, 5.1 and 8 %, in the dark, and of wood or iron under an 800 W/m²
/// sun, ends near one temperature through (surface within 3 K of its core
/// after 30 s), and the two pieces either side of the line end within 3 K
/// of each other. (Stone in the sun: bug 74, below.)
#[test]
fn thin_dense_pieces_keep_one_temperature_through() {
    use fv_core::{rad::Sky, substance::*};
    for (name, sky, subs) in [("dark", Sky::NIGHT, [WOOD, STONE, IRON].as_slice()), ("sun", overhead_sun(), [WOOD, IRON].as_slice())] {
        for &sub in subs {
            let mut ends = Vec::new();
            for share in [10, 30, 49, 51, 80] {
                let (ts, tc) = thin_piece_after_30_s(sub, share, sky);
                assert!((ts - tc).abs() <= 3.0, "{name}, substance {sub}, {share} ‰: surface {ts:.1} °C against its core's {tc:.1}");
                ends.push(tc);
            }
            assert!((ends[2] - ends[3]).abs() <= 3.0, "{name}, substance {sub}: 4.9 % ends at {:.1} °C, 5.1 % at {:.1}", ends[2], ends[3]);
        }
    }
}

/// Bug 74: a thin slab of stone in the sun, either side of 5 %. The steady
/// drop through a slab heated on one face is q·a·L/k: 800 W/m² × about 0.7
/// absorbed × 5 mm ÷ 2 W/(m·K) = 1.4 K across all of it, less to its middle,
/// so its surface and core end within 3 K. Here the 5.1 % slab's surface is
/// 5 K over its core (it conducts to it as a full 10 cm cell would), and
/// the 4.9 % one takes almost no sun (below 5 % a dense solid lets light
/// through as air does): 15.2 against 21.0 °C at the surface.
#[test]
fn a_thin_stone_slab_in_the_sun_keeps_one_temperature_through() {
    let mut ends = Vec::new();
    for share in [30, 49, 51, 80] {
        let (ts, tc) = thin_piece_after_30_s(fv_core::substance::STONE, share, overhead_sun());
        assert!((ts - tc).abs() <= 3.0, "{share} ‰: surface {ts:.1} °C against its core's {tc:.1}");
        ends.push(ts);
    }
    assert!((ends[1] - ends[2]).abs() <= 3.0, "4.9 % ends with its surface at {:.1} °C, 5.1 % at {:.1}", ends[1], ends[2]);
}

/// Bug 34 (nightly soak seed 72, 24 Dec), WO25: placed grass isn't alive, so
/// the day's marking writes to it; by then its brick is held coarsely and
/// isn't resident, and the write is out of bounds. In the browser that ends
/// the page. Since b1abab7 (`Column::mark_living`).
#[test]
fn a_day_passes_over_grass_put_down_in_a_valley() {
    play("fv-soak 1\nscene valley 8 93255\nput lo37 lo31 -1 1x1x1 solid:3 5\nstep 39\ngrow 1\n");
}

/// Bug 35 (host p8 seed 6300148): a heated puddle boils down to its last
/// microgram, which keeps the heat of the 52 mg that has just boiled off:
/// 8.6 J, which reads as 2,000,000 °C. It passes to the air in three ticks.
/// Rare: none of 120 other heated puddles did it.
#[test]
fn the_last_of_a_boiling_puddle_keeps_no_extra_heat() {
    play("fv-soak 1\nscene ground 8 8 8 1\nput lo0 lo1 -1 3x2x3 water:1000 15\nheat hi24 lo1 1 500 100\n");
}

/// Bug 36 (host p7 seed 6500086): stone put into the ground at 300 °C pushes
/// steam into the 15 °C stone under it, where it stays as steam: 21 g/L after a
/// second, some 1,600 times what saturated air holds there, instead of
/// condensing. The hot stone itself keeps to saturation (bug 10's fix).
#[test]
fn steam_let_into_cool_stone_condenses() {
    play("fv-soak 1\nscene ground 8 8 8 1\nput lo17 hi27 -2 1x1x1 solid:1 300\nstep 20\n");
}

/// A cool surface over a white-hot core (stone and soil from about 2,000 K)
/// that steam condenses on: nine tenths of the dew goes into the core and is
/// warmed there at the surface's expense, more than its latent heat pays for,
/// and the surface ends below 0 K. Found by fuzzing single cells after bug
/// 36's fix, which makes it reachable at 2,000 K and 1 g of steam; before it,
/// dew formed slower and it took about 3,500 K and 20 g (both cases here).
#[test]
fn steam_on_a_cool_crust_over_a_white_hot_core_keeps_it_above_0_k() {
    use fv_core::{cell::Cell, chem::react_cell, substance::*, tables::tables, units::*};
    let subs = table();
    let bad: Vec<String> = [(1_000i64, 2_000i64, 1i64), (100, 3_500, 20)].iter().filter_map(|&(share, core, g)| {
        let mut c = Cell::solid_of(STONE, share, 0, celsius(15), &subs);
        let cool = Temperature(285_000);
        c.gas[Gas::Vapour as usize] = grams(g);
        c.energy = c.gas_capacity() * cool + c.latent();
        c.skin = c.skin_capacity(&subs) * cool;
        c.solid_energy = c.core_capacity(&subs) * Temperature(core * 1_000);
        (0..200).find_map(|tick| {
            c = react_cell(c, &subs, tables(), celsius(15), 100, 0, 0);
            (c.skin.0 < 0).then(|| format!("{share} permille of stone, its core at {core} K, {g} g of steam: surface at {:.1} K after {tick} ticks", c.surface_temperature(&subs).0 as f64 / 1e3))
        })
    }).collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Bug 37 (host p8 seed 6300368): in a 4 m/s wind a coarse cell beside a wooden
/// wall loses about 9 g of its 24 g of air at each coarse step and gets none
/// back, until its water vapour goes below zero. Only that is checked here:
/// bug 19's thin air can come first in the same scene.
#[test]
fn a_wall_in_the_wind_leaves_coarse_air_above_zero() {
    let sc = fv_soak::Scenario::parse("fv-soak 1\nscene valley 8 339312\nput lo70 lo34 0 1x6x4 solid:5 15\nstep 1\nwind 3383 2284\nstep 60\n").unwrap();
    fv_soak::watch(&sc, |s, tick| assert!(s.sim().first_impossible().is_none(), "tick {tick}: {:?}", s.sim().first_impossible()));
}

/// Not an engine bug: the case that corrected the rule for steam in dry pores
/// (`Steam`, lead 24 Dec 11:41). Host p4 seed 7100599: stone put into the ground
/// at 300 °C; one cell boils dry and takes steam from the wet stone beside it.
#[test]
fn dry_stone_may_take_steam_from_wet_stone() {
    play(r#"
fv-soak 1
scene ground 8 24 16 539368
step 2
grow 91
step 1
grow 91
step 3
step 5
grow 91
step 5
grow 91
step 5
step 1
step 2
step 1
plant hi39 lo1 spruce
step 1
step 2
step 5
step 20
step 5
put hi17 lo0 -2 1x3x3 solid:1 300
heat hi30 lo1 2 250 100
"#);
}

/// Bug 38 (host p4 seed 7100722): in water standing with open air at its sides,
/// the air left above it in its cell is pressed ever denser: 5 ml over 995 g of
/// water holds 30 g/L after one tick and 117 g/L after a second (normal: 1.2).
/// About half a gram goes in however little room there is. In a pool with solid
/// sides it stays normal. Older than e5b88fe.
#[test]
fn air_over_standing_water_stays_normal() {
    use fv_core::{cell::Cell, rad::Sky, sim::Sim, substance::*, units::*, world::World};
    let t = celsius(15);
    let mut w = World::new(8, 8, 10, 1, t);
    let subs = w.subs.clone();
    for y in 0..8 { for x in 0..8 { for z in 0..2 { w.set(x, y, z, Cell::solid_of(STONE, 1_000, 2, t, &subs)) } } }
    let mut c = Cell::air(t, &subs);
    c.water = Mass(995_000_000);
    let ml = c.gas_volume_ml(&subs);
    for g in &mut c.gas { g.0 = g.0 * ml / 1_000 }
    c.set_temperature(t, &subs);
    w.set(3, 3, 2, c);
    let mut sim = Sim::new(w, Sky::NIGHT);
    for tick in 1..=100 {
        sim.step();
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {tick}");
        let c = sim.world.get(3, 3, 2);
        let per_ml = c.gas_mass().0 / c.gas_volume_ml(&subs).max(1);
        assert!(per_ml < 2_400, "tick {tick}: {per_ml} µg of air a ml over the water, normally 1,200");
    }
}

/// Bug 47 (host p8 seed 6300789): nothing burns and nothing hotter than 30 °C
/// is put down, yet when a stone block's ground turns from coarse to fine, the air
/// in its pores is up to 3,063 °C hotter than the stone (4,467 °C when found).
/// The general limit on a gas's temperature can miss that, so the air in every
/// stone here must stay within 50 K of its stone. That is a check of stability, not
/// a physical limit: twice the most seen in nine other valleys with such blocks
/// (0 to 3 K in seven, 17 and 26 K in two, 25 Dec), and far below the fault. Four timings, so that no fix elsewhere can
/// hide it by moving the scene a little: 730 to 3,063 K on 25 Dec.
#[test]
fn stone_air_stays_cool_when_its_ground_turns_fine() {
    let mut bad = Vec::new();
    for wait in [6, 12, 20, 40] {
        let sc = fv_soak::Scenario::parse(&format!("fv-soak 1\nscene valley 8 666643\nput lo50 lo13 0 1x4x2 solid:1 15\nput lo22 lo67 0 6x1x2 solid:6 15\nput lo70 lo43 0 2x2x1 solid:1 15\nput lo69 lo68 0 5x5x1 solid:1 30\nstep {wait}\nput lo35 lo8 0 1x3x4 solid:6 15\nput lo18 lo12 0 6x6x1 solid:2 15\nput lo5 lo21 0 3x5x1 solid:5 15\nstep 200\n")).unwrap();
        if wait == 6 { if let Err(f) = fv_soak::run(&sc, &fv_soak::Opts::default()) { bad.push(format!("{f:?}")) } }
        let mut worst = (0, 0);
        fv_soak::watch(&sc, |s, t| {
            let w = &s.sim().world;
            for c in w.cells.iter().filter(|c| c.substance == fv_core::substance::STONE && c.gas_mass().0 > 0) {
                worst = worst.max(((c.gas_temperature().0 - c.surface_temperature(&w.subs).0).abs(), t));
            }
        });
        if worst.0 > 50_000 { bad.push(format!("blocks {wait} ticks apart: air {} K off its stone at tick {}", worst.0 / 1_000, worst.1)) }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Bug 47's cause, seen before any ground turns fine: a generated valley's
/// ground the pool doesn't hold, in a 40 cm cell with no open air (stone
/// in a lake's bed), next to fine ground. Each tick the fine level's
/// radiation and conduction change that ground's solids and water (read
/// afresh from the generated or kept ground the next tick, so the same
/// change comes again), and all of it went to the cell's few mg of pore air:
/// 1,266 K off its ground within 60 ticks on main (thousands later, what
/// the refine then found). Every such coarse cell's air, every coarse step,
/// within 50 K of its ground's mean surface.
#[test]
fn coarse_pore_air_keeps_to_its_ground() {
    use fv_core::{cell::Cell, substance::GASES, units::{Energy, Mass}};
    let sc = fv_soak::Scenario::parse("fv-soak 1\nscene valley 8 483895\nput lo10 lo68 0 3x1x2 solid:1 15\nput lo59 lo57 0 1x1x4 solid:5 15\nput lo15 lo5 0 4x4x1 solid:2 30\nput lo45 lo36 0 6x1x5 solid:5 15\nstep 60\n").unwrap();
    let (mut worst, mut seen) = ((0, 0, [0; 3]), 0);
    fv_soak::watch(&sc, |s, tick| {
        let sim = s.sim();
        let (Some(lv), w) = (sim.levels.as_ref(), &sim.world) else { return };
        if lv.sub != 0 { return }
        for (c, f) in lv.coarse.iter().enumerate() {
            // (Pore air only: a 40 cm cell with open air holds over 200 mg.)
            let gas: i64 = f[..GASES].iter().sum();
            if lv.covered(c) || gas <= 0 || gas > 200_000 { continue }
            let c3 = lv.cxyz(c);
            let (mut sum, mut n, mut open) = (0, 0, false);
            for k in 0..64 {
                let cell = lv.ghost_cell(w, c3[0] * 4 + k % 4, c3[1] * 4 + k / 4 % 4, c3[2] * 4 + k / 16);
                if cell.permeable(&w.subs) && cell.gas_volume_ml(&w.subs) > 0 { open = true; break }
                if cell.has_solid() { sum += cell.surface_temperature(&w.subs).0; n += 1 }
            }
            if open || n == 0 { continue }
            seen += 1;
            let mut air = Cell::default();
            for k in 0..GASES { air.gas[k] = Mass(f[k]) }
            air.energy = Energy(f[GASES]);
            worst = worst.max(((air.gas_temperature().0 - sum / n).abs(), tick, c3));
        }
    });
    assert!(seen > 0, "no coarse cell of ground without open air was seen");
    assert!(worst.0 <= 50_000, "pore air {} K off its ground at tick {}, 40 cm cell {:?}", worst.0 / 1000, worst.1, worst.2);
}

/// Bug 135: a 40 cm cell of stone holds only pore air, and the coarse step
/// never let that air trade with its own stone (only stone faces onto
/// open cells traded, with those cells' air). Stone placed at 400 °C on
/// soil in a box at coarse level: its pore air fell to about 300 K in 200
/// ticks, 374 K below the stone. Every coarse step, every 40 cm cell with
/// no 10 cm cell that carries air, its air within 20 K of its solids' mean;
/// and the books closed.
#[test]
fn stone_s_own_pore_air_keeps_to_it() {
    use fv_core::{cell::Cell, levels::Params, rad::Sky, sim::Sim, substance::{GASES, SOIL, STONE}, units::{celsius, Energy, Mass}, world::World};
    let n = 32;
    let mut w = World::new(n, n, 24, 7, celsius(15));
    let subs = w.subs.clone();
    let (soil, hot) = (Cell::solid_of(SOIL, 1000, 100, celsius(15), &subs), Cell::solid_of(STONE, 1000, 0, celsius(400), &subs));
    for z in 0..12 { for y in 0..n { for x in 0..n { w.set(x, y, z, soil) } } }
    for z in 12..20 { for y in 8..16 { for x in 8..16 { w.set(x, y, z, hot) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let (bx, by, bz) = (sim.world.bx, sim.world.by, sim.world.bz);
    let mut coarse = vec![true; bx * by * bz];
    *coarse.last_mut().unwrap() = false;
    sim.enable_levels(Params { sparse: false, regrid_every: 0, ..Params::default() }, &coarse);
    let (mut worst, mut seen) = ((0i64, 0, [0usize; 3]), 0);
    for t in 0..200 {
        sim.step();
        let lv = sim.levels.as_ref().unwrap();
        if lv.sub != 0 { continue }
        let w = &sim.world;
        for (c, f) in lv.coarse.iter().enumerate() {
            let gas: i64 = f[..GASES].iter().sum();
            if lv.covered(c) || gas <= 0 { continue }
            let c3 = lv.cxyz(c);
            let (mut sum, mut k, mut open) = (0, 0, false);
            for kid in 0..64 {
                let cell = w.get(c3[0] * 4 + kid % 4, c3[1] * 4 + kid / 4 % 4, c3[2] * 4 + kid / 16);
                if fv_core::transport::carries(cell, &w.subs) || !cell.has_solid() { open = true; break }
                sum += cell.solid_temperature(&w.subs).0;
                k += 1;
            }
            if open { continue }
            seen += 1;
            let mut air = Cell::default();
            for g in 0..GASES { air.gas[g] = Mass(f[g]) }
            air.energy = Energy(f[GASES]);
            worst = worst.max(((air.gas_temperature().0 - sum / k).abs(), t, c3));
        }
    }
    assert!(seen > 0, "no 40 cm cell of stone was seen");
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "the books");
    assert!(worst.0 <= 20_000, "pore air {} K off its stone at tick {}, 40 cm cell {:?}", worst.0 / 1000, worst.1, worst.2);
}

/// Bug 47's pattern in a box (not generated) with levels: heat the fine
/// level gave a kept cell that no store kept went to its 40 cm cell's air,
/// and the cell, kept as it was, took the same again next tick. Open water
/// in a coarse brick (`keeps_heat` left it out), and in a sparse box the
/// kept solids of a brick in a window that the pool doesn't hold. Here a
/// pool on soil, its 40 cm cells' only air the soil's pores, beside stone
/// at 400 °C, in a box held whole (radiation, `after_radiation`) and in a
/// sparse one (`window_back`), whose window also holds unheld ground and
/// a pool by the stone. In 200 ticks that air was 462, 327 and 334 K off
/// what it sits in. Every coarse cell with open water or of an unheld brick,
/// every coarse step, its air within 50 K of the mean of its solids and water.
#[test]
fn pool_air_in_a_box_keeps_to_its_ground() {
    use fv_core::{cell::Cell, levels::{Levels, Params}, rad::Sky, sim::Sim, substance::{GASES, SOIL, STONE}, units::{celsius, Energy, Mass}, world::World};
    let worst = |lv: &Levels, w: &World, worst: &mut (i64, [usize; 3]), seen: &mut u64| for (c, f) in lv.coarse.iter().enumerate() {
        let gas: i64 = f[..GASES].iter().sum();
        if lv.covered(c) || gas <= 0 { continue }
        let c3 = lv.cxyz(c);
        let held = w.index.slot(c3.map(|v| (v / 2) as i32)).is_some();
        let (mut sum, mut n, mut wet) = (0, 0, false);
        for k in 0..64 {
            let cell = w.get(c3[0] * 4 + k % 4, c3[1] * 4 + k / 4 % 4, c3[2] * 4 + k / 16);
            wet |= cell.open_water();
            if cell.has_solid() { sum += cell.surface_temperature(&w.subs).0; n += 1 }
        }
        if n == 0 || held && !wet { continue }
        *seen += 1;
        let mut air = Cell::default();
        for k in 0..GASES { air.gas[k] = Mass(f[k]) }
        air.energy = Energy(f[GASES]);
        let d = (air.gas_temperature().0 - sum / n).abs();
        if d > worst.0 { *worst = (d, c3) }
    };
    let mut bad = Vec::new();
    for sparse in [false, true] {
        let n = if sparse { 48 } else { 32 };
        let mut w = World::new(n, n, 24, 7, celsius(15));
        let subs = w.subs.clone();
        let (soil, pool, hot) = (Cell::solid_of(SOIL, 1000, 100, celsius(15), &subs), Cell::puddle(100, celsius(15), &subs), Cell::solid_of(STONE, 1000, 0, celsius(400), &subs));
        for z in 0..10 { for y in 0..n { for x in 0..n { w.set(x, y, z, soil) } } }
        let mut fill = |x: std::ops::Range<usize>, y: std::ops::Range<usize>, z: std::ops::Range<usize>, c: Cell| for z in z.clone() { for y in y.clone() { for x in x.clone() { w.set(x, y, z, c) } } };
        if sparse {
            // Stone in a held coarse brick, a pool held and one not beside it.
            fill(24..40, 20..24, 6..12, hot);
            fill(16..24, 16..24, 10..12, pool);
            fill(24..40, 24..28, 10..12, pool);
        } else {
            fill(8..16, 8..16, 10..12, pool);
            fill(16..20, 8..16, 10..16, hot);
        }
        let mut sim = Sim::new(w, Sky::NIGHT);
        let (bx, by, bz) = (sim.world.bx, sim.world.by, sim.world.bz);
        let mut coarse = vec![true; bx * by * bz];
        if sparse {
            // An L of fine bricks: its window's box holds a corner of ground the pool doesn't.
            for [x, y] in [[1, 1], [4, 1], [1, 4]] { coarse[x + bx * y] = false }
        } else {
            *coarse.last_mut().unwrap() = false;
        }
        sim.enable_levels(Params { sparse, regrid_every: 0, ..Params::default() }, &coarse);
        let (mut most, mut seen) = ((0, [0; 3]), 0);
        for _ in 0..200 {
            sim.step();
            let lv = sim.levels.as_ref().unwrap();
            if lv.sub == 0 { worst(lv, &sim.world, &mut most, &mut seen) }
        }
        assert!(seen > 0, "sparse {sparse}: no coarse cell of water or unheld ground was seen");
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "sparse {sparse}: the books");
        if most.0 > 50_000 { bad.push(format!("sparse {sparse}: air {} K off its ground, 40 cm cell {:?}", most.0 / 1000, most.1)) }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Bug 20 again, with some of the grass still unburnt (host p9 seed 6900180,
/// host p8 seed 6335034): half a gram of glowing grass has no surface area, so
/// its core, over 374 °C, still holds liquid water.
#[test]
fn half_burnt_grass_keeps_liquid_water() {
    play("scene ground 8 8 8 497754\nneed burning > 0\ngrow 1\ngrow 30\ngrow 91\ngrow 91\ngrow 91\nwind -1237 -1849\ngrow 30\nheat lo1 hi1 0 500 20\nheat hi1 lo1 1 400 60\n");
}

/// Bug 48 (host p7 seeds 6500444 and 6200733): grass a flame touched for a
/// third of a second, in a breeze that puts it out, goes on turning to gas at
/// the full rate of burning, with no flame and its surface as cool as the air,
/// until it is gone (1.8 g over 12 s). The heat that takes comes out of the
/// tuft, so on a cold day it freezes.
#[test]
fn grass_stops_burning_when_its_flame_goes_out() {
    let mut s = fv_soak::start(fv_soak::Scene::Ground { nx: 16, ny: 16, nz: 12, seed: 1 }).unwrap();
    for _ in 0..4 { s.grow_days(91); }
    s.set_wind(1500, 0);
    let z = s.ground(8, 8).max(0);
    // Each cell's ticks in a row, and µg lost, with no flame and nothing over 50 °C.
    let mut cold = std::collections::BTreeMap::<usize, (u32, i64)>::new();
    for t in 0..306 {
        if t < 6 { s.heat(8, 8, z, 500); }
        let before: Vec<i64> = s.sim().world.cells.iter().map(|c| c.solid_mass().0).collect();
        s.step(1);
        let w = &s.sim().world;
        for (i, c) in w.cells.iter().enumerate() {
            let lost = before[i] - c.solid_mass().0;
            let hot = c.surface_temperature(&w.subs).celsius_f64().max(c.gas_temperature().celsius_f64()) > 50.0;
            if c.front == 0 || c.flame.0 > 0 || hot || lost <= 0 { cold.remove(&i); continue }
            let e = cold.entry(i).or_default();
            *e = (e.0 + 1, e.1 + lost);
            // (Two seconds is ample for the last of the heat to leave.)
            assert!(e.0 <= 40, "tick {t}: cell {i} has lost {} mg in {} ticks with its flame out, its surface at {:.1} °C", e.1 / 1000, e.0, c.surface_temperature(&w.subs).celsius_f64());
        }
    }
}

/// Plays `ticks` ticks of `s`, a flame held to (8, 8, z) for the first `held`,
/// and fails if any cell goes on losing fuel for over 40 ticks (two seconds, as
/// in bug 48's test) with nothing in it over 50 °C, lit or not.
fn nothing_burns_away_cool(mut s: fv_wasm::sandbox::Sandbox, z: i32, held: u32, ticks: u32) {
    // Each cell's ticks in a row, and µg lost, with nothing over 50 °C,
    // counted from when the flame is lifted (lead, 30 Dec): while it is held
    // it lights what it touches whatever that cell's own heat, as a held
    // flame should (bug 94), so a cool cell burning then is no fault.
    let mut cool = std::collections::BTreeMap::<usize, (u32, i64)>::new();
    for t in 0..ticks {
        if t < held { s.heat(8, 8, z, 500); }
        let before: Vec<(u8, i64)> = s.sim().world.cells.iter().map(|c| (c.substance, c.solid_mass().0)).collect();
        s.step(1);
        let w = &s.sim().world;
        for (i, c) in w.cells.iter().enumerate() {
            let lost = before[i].1 - c.solid_mass().0;
            let surface = c.surface_temperature(&w.subs).celsius_f64();
            if t < held || c.front == 0 || lost <= 0 || before[i].0 != c.substance || surface.max(c.gas_temperature().celsius_f64()) > 50.0 { cool.remove(&i); continue }
            let e = cool.entry(i).or_default();
            *e = (e.0 + 1, e.1 + lost);
            assert!(e.0 <= 40, "tick {t}: cell {i} has lost {} mg in {} ticks, its surface at {surface:.1} °C, lit: {}", e.1 / 1000, e.0, c.lit);
        }
    }
}

/// Bug 66 (WO25, 25 Dec): bug 48 with its flame not quite out. A trace of gas
/// burning in the cell keeps it "lit", and while it is lit its front turns fuel
/// to gas at the full rate however cool it is. The same tuft in the same
/// 1.5 m/s, the flame held half a second: it loses nearly all it has with
/// nothing in the box over 57 °C.
#[test]
fn grass_barely_alight_does_not_burn_away_cool() {
    let mut s = fv_soak::start(fv_soak::Scene::Ground { nx: 16, ny: 16, nz: 12, seed: 1 }).unwrap();
    for _ in 0..4 { s.grow_days(91); }
    s.set_wind(1500, 0);
    let z = s.ground(8, 8).max(0);
    nothing_burns_away_cool(s, z, 10, 150);
}

/// Bug 66 in moss, where it is worst (lead, 25 Dec): a patch well lit, the
/// flame held four seconds, in a 4 m/s wind. It burns nearly all its fuel
/// under 50 °C, and does in any wind.
#[test]
fn moss_in_a_wind_does_not_burn_away_cool() {
    let mut s = fv_soak::start(fv_soak::Scene::Ground { nx: 16, ny: 16, nz: 14, seed: 1 }).unwrap();
    for _ in 0..4 { s.grow_days(91); }
    s.set_wind(4000, 0);
    let z = s.ground(8, 8).max(0) + 1;
    s.put_box(6, 6, z, 9, 9, z, "solid", fv_core::substance::MOSS, true, 0, 10.0).unwrap();
    s.step(2);
    nothing_burns_away_cool(s, z, 80, 400);
}

/// Bug 65 (host p8 seed 6301524; p2, p3, p4, p7 and p10 too): a flame gives
/// a scrap of grass the burning rate of a full tuft. After a winter, 46 mg of
/// it goes on losing 8.9 mg a tick while it is lit, more than its own heat can
/// pay for: its surface falls from 80 to -153 °C in four ticks.
#[test]
fn a_burning_scrap_of_grass_stays_warm() {
    play("scene valley 8 791110\nneed burning > 0\nheat hi0 lo1 0 250 20\ngrow 91\nstep 25\n");
    // (Since the plants landing of 27 Dec that scene no longer comes near it. These do: moss that
    // chills itself to -43 °C as it burns, in a wind, and a wisp of leaf at -67 °C.)
    use fv_soak::meta::{check_scrap, Scrap};
    // (And milder, above freezing: dry lit grass and leaves a few degrees below
    // the air, the grass from the push soak on b9ca854, 30 Dec.)
    // (And kindling, lit, whose surface fell to -24.8 °C before it warmed: the
    // nightly soak of 30 Dec, seed 2308000394, its fourth scrap.)
    for seed in [1_005, 1_019, 121_600_036, 655, 9_232_001_579] { check_scrap(&Scrap::random(seed)).unwrap() }
}

/// Bug 65, for its fix (lead, 25 Dec): lit grass burns in proportion to what
/// is there. A 46 mg scrap, a third of a tuft and a full one, each dry, at
/// 150 °C and with its front a third of the way through, lose the same share
/// of what can burn in a tick. (The scrap loses 25 times the full tuft's.)
#[test]
fn grass_of_any_size_burns_in_proportion_to_what_is_left() {
    use fv_core::{chem, cell::Cell, substance::*, tables::tables, units::*};
    let subs = table();
    let full = subs[GRASS as usize].full_mass.0;
    let share = |solid: i64| {
        let mut c = Cell::air(celsius(15), &subs);
        c.substance = GRASS;
        for (m, part) in c.solid.iter_mut().zip(subs[GRASS as usize].composition) { m.0 = solid * part / 1000 }
        c.set_temperature(celsius(150), &subs);
        c.lit = true;
        c.front = 21_845;
        chem::pyrolysis_rate(&c, &subs, tables()).0 as f64 / c.solid[0].0 as f64
    };
    let whole = share(full);
    for solid in [46_000, full / 3] {
        let ratio = share(solid) / whole;
        assert!((0.8..=1.25).contains(&ratio), "{} mg of grass burns {ratio:.1} times as fast for its size as a full tuft of {} mg", solid / 1000, full / 1000);
    }
}

/// Bug 68 (host p9 seed 7400074): a block of leaves falls asleep 16.9 mm into
/// the ground, past the engine's own 10 mm. In that tick a loose row of stones
/// beside it settles into the grid a cell higher than it lay. It hangs on exact
/// timing: without the walker or the seedling, both elsewhere, it doesn't come.
/// Fixed by d625b52 (nothing falls asleep inside cells that others took that tick):
/// it failed at 6edad3b, and passed there with that change alone.
#[test]
fn leaves_do_not_fall_asleep_in_the_ground_beside_settling_stones() {
    play("scene campfire 16 16 495657\nput hi0 hi27 2 4x2x3 solid:4 99\nstep 2\nstep 30\nbody lo38 hi25\nwalk hi33 hi0 walk\nstep 197\nplant hi35 hi35 hazel\nstep 2\nstep 2\nstep 1\nstep 5\n");
}

/// Bug 69 (25 Dec, checking bug 62's fix): one cell dug in a valley with an old
/// plant, grown a month and rotted a year, loads the ground round the plant in
/// fine detail and never lets it go: 88 bricks thirty seconds later, with
/// nothing burning and nothing loose, and seven times a tick's budget. Every
/// tick after the dig, for good. In 91 of 100 digs in 25 valleys none are left after five
/// seconds. The tree's bricks, shaped as generated (only their heat and water had
/// changed) on ground that rotted, were never let go coarse again. Fixed so they are;
/// and, once coarse, the check for fallen ground must not load them again every few
/// seconds (it did on the way: up to 277 bricks fine by tick 400).
#[test]
fn a_dig_does_not_keep_an_old_valley_in_fine_detail() {
    let sc = fv_soak::Scenario::parse("scene valley 16 43661\nstep 60\ngrow 30\nstep 5\nrot 31536000\nstep 4\nput hi27 lo2 2 1x1x1 air 15\nstep 300\n").unwrap();
    let (mut n, mut worst) = (0, (0, 0));
    fv_soak::watch(&sc, |s, _| {
        n += 1;
        let left = s.sim().levels.as_deref().map_or(0, |l| l.is_coarse.len() - l.coarse_bricks());
        // From four seconds after the dig, at step 69 (the dug cell's own brick and those round it).
        if n >= 69 + 80 && left > worst.0 { worst = (left, n) }
    });
    assert!(worst.0 <= 27, "{} bricks are in fine detail at step {} of the scene, from four seconds after one cell was dug, with nothing burning", worst.0, worst.1);
}

/// Bug 30 with no room or burrow (host p8 seed 6320281): three cells of leaves
/// at 5 °C, buried two cells deep in 15 °C ground, lose all but a few mg of
/// their air in six seconds, and their water then freezes. Put in at the
/// ground's own temperature, they keep it.
#[test]
fn buried_leaves_keep_their_air() {
    play("scene ground 8 8 8 1\nput hi6 hi1 -2 3x1x1 solid:4 5\nstep 154\n");
}

/// Bugs 46 and 58 (host p2 seed 5003557): a block of grass dropped beside a campfire
/// breaks up, and one cell of it comes to rest 70.7 mm inside another. A few
/// ticks before, a falling cell stays over 10 mm inside a resting one for ten
/// ticks. It hangs on exact timing: changes to grass and rot hid it the same
/// evening (c05ec36 to 30e4ec9). From 6e98ccc, when dead matter began to rot fully, it
/// failed as bug 58: a falling cell was 22.9 mm inside a sleeping one, and no less a tick
/// later, pressed in by its neighbours. Now what is over 10 mm into a sleeping piece is
/// moved out of it (`push_out`).
#[test]
fn fallen_grass_does_not_rest_inside_other_grass() {
    play("scene campfire 16 16 132958\nneed bodies.asleep > 0\ngrow 91\nstep 1\nstep 3\nstep 60\nstep 20\nstep 3\nstep 5\nplant lo14 hi19 birch\nrot 7862400\ngrow 91\nstep 200\nput hi24 hi18 2 4x4x3 solid:3 15\nstep 2\nstep 2\nwind -293 1656\nrot 3600\nstep 5\nstep 1\nstep 60\ngrow 91\nstep 60\nbody lo1 lo1\nstep 20\n");
}

/// Bug 46 (host p8 seed 6320533): a block of stone is let go where a block of ore lies
/// loose, half a cell inside it. Rapier left them so, and one fell asleep 47.9 mm inside
/// the other. (Only how they lie is checked: bug 12's air in ore comes first in a full
/// check.)
#[test]
fn dropped_ore_and_stone_do_not_sleep_inside_each_other() {
    let sc = fv_soak::Scenario::parse("fv-soak 1\nscene ground 16 16 16 1\nput lo31 lo1 2 4x4x3 solid:9 15\nstep 1\nstep 1\nput hi1 lo0 2 2x3x2 solid:1 5\nstep 80\n").unwrap();
    let (mut landing, mut bad, mut deep, mut parted, mut rest) = (fv_soak::Landing::default(), None, [0; 2], 0, false);
    fv_soak::watch(&sc, |s, t| {
        if bad.is_none() { bad = landing.check(s).map(|f| (t, f.1)) }
        let sim = s.sim();
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {t}");
        (deep, parted, rest) = ([sim.bodies.max_sleep_pair_um, sim.bodies.max_sleep_depth_um], sim.bodies.parted, !sim.bodies.in_flight());
    });
    assert_eq!(bad, None);
    assert!(deep.iter().all(|d| *d <= 10_000), "one fell asleep {} µm inside the other or {} in the ground", deep[0], deep[1]);
    assert!(parted > 0 && rest, "parted {parted} times; at rest {rest}");
}

/// Bug 46, its other end (host p8 seed 6301050): leaves and soil dropped beside
/// each other and set alight. The soil fell through the leaves and the grass, which hold
/// nothing up, and lay in their cells; so when it got hot it found no room to be squared up
/// into the grid and couldn't burn. Now it pushes them out of its place (`push_litter_aside`).
#[test]
fn a_hot_sleeping_piece_finds_room_to_burn() {
    play("scene ground 8 8 16 1\nneed bodies.heat_snap_tries > 0\nput hi39 lo0 2 3x4x2 solid:4 15\nheat hi12 hi37 2 500 50\nput hi22 hi30 3 3x2x3 solid:2 90\nheat lo29 lo32 2 400 25\n");
}

/// Bug 46's other end again (seed 1003999, found by the soak tester on the fix; 6322167 is the
/// same): three cells of leaves alight, asleep in a corner of the box, with grass in one of
/// their places and a standing twig, a living plant's, in another. As one block they had no
/// room in the grid, and lay there hot without burning. Now they come apart (`come_apart`).
#[test]
fn burning_leaves_against_a_standing_twig_find_room() {
    play("scene ground 12 24 24 969395\nstep 5\nplant lo0 lo1 spruce\nstep 1\ngrow 365\nstep 3\ngrow 91\nheat lo0 lo0 0 250 20\n");
}

/// The last of bug 46 (seed 5005629): a trunk burnt through lets its crown fall, 2,396 cells of
/// leaves, which had no room as one block among the other trees and so lay there hot without
/// burning. Now it sheds its lowest leaves, a few at a time (`shed`): all at once, the air they
/// put out of their places was twice as dense beside it.
#[test]
fn a_burning_fallen_crown_finds_room() {
    play("scene valley 12 990998\nneed bodies.heat_snap_tries > 0\nheat lo14 lo1 -1 400 200\nstep 100\n");
}

/// Bug 54 (host p2 seed 5003699, host p8 seed 6301241): a valley with a tree,
/// saved just after a month's growth, plays on differently once loaded. The
/// levels keep each coarse cell's background air for the solids it held
/// (`GenLevels::bg`); growth changes the solids and the running world keeps the
/// old figures, while the loaded one works them out afresh. (Fixed: a save
/// keeps them where they differ, `Levels::export_noted`. It was refined ground,
/// caught mid coarse step. The world's hash doesn't cover those figures, so
/// this test and `a_day_passes_over_grass_put_down_in_a_valley` are all that
/// would show a load that lost them.)
#[test]
fn a_valley_saved_after_growth_plays_on_the_same() {
    play("scene valley 8 347527\nplant lo16 hi39 birch\ngrow 1\nstep 1\ngrow 30\n");
}

/// Bug 57 (local seed 1003701, host p10 seed 6601107): 250 J in one tick turns
/// all but 9 mg of a 2.5 g tuft to gas, and the scrap left has its surface at
/// −129 °C and its core at over 200 °C. (Filed under bug 20 at first: the scrap
/// had no surface area then. It has now, since 77c2ccb, and freezes all the
/// same. Nor is it bug 48.)
#[test]
fn a_burnt_scrap_of_grass_stays_warm_in_warm_air() {
    play("scene valley 8 241278\nneed burning > 0\ngrow 7\nheat hi9 hi0 2 500 10\ngrow 91\nheat hi0 hi0 0 250 1\n");
}

/// Bug 55 (host b13 seed 6700919): a hurt person's blood runs up to 1.5 m over
/// the ground (`bleed::runs`), onto soil in a brick that isn't loaded, and
/// `bleed::put` writes there with `Sim::place`: a crash.
#[test]
fn blood_can_run_onto_ground_that_is_not_loaded() {
    play("scene valley 16 1023932\nstep 1\nwind -2935 -1817\nbody hi19 lo0\nwalk lo31 hi1 walk\nstep 1\nheat lo1 hi0 1 400 1\nstep 5\nheat lo1 hi1 -1 500 5\nstep 5\nwind -1010 2430\nstep 200\n");
}

/// Bug 56 (host p8 seed 6320681): a tuft of grass settles on the bottom of a
/// lake, and the last of the air it brought down has nowhere to go within reach.
/// `displace`'s last resort puts it in the nearest open cell whatever that
/// holds: here a cell full of water, 31 mg of air in 0 ml.
#[test]
fn air_a_sinking_tuft_brings_down_does_not_go_into_full_water() {
    play("scene valley 12 184323\nput hi1 hi0 3 3x3x2 solid:3 5\nstep 40\n");
}

/// Bug 58 (host b13 seed 6700978; this case found by a search on main): a piece
/// may be over 10 mm into a sleeping one while it lands, as long as that
/// shrinks every tick (lead, 24 Dec). Pressed by others coming down on it, a
/// cell of iron goes in deeper instead. (Only the landing is checked:
/// bug 12's air in iron comes first in a full check.)
#[test]
fn a_pile_presses_no_piece_deeper_into_a_resting_one() {
    let sc = fv_soak::Scenario::parse("fv-soak 1\nscene ground 16 16 24 20533\nput lo6 lo5 2 1x1x1 solid:8 15\nstep 6\nput lo8 lo5 9 1x1x1 solid:7 15\nput lo7 lo3 6 1x3x2 solid:1 15\nput lo9 lo4 11 2x2x2 solid:5 15\nstep 60\n").unwrap();
    let (mut landing, mut bad) = (fv_soak::Landing::default(), None);
    fv_soak::watch(&sc, |s, t| if bad.is_none() { bad = landing.check(s).map(|f| (t, f.1)) });
    assert_eq!(bad, None);
}

/// Bug 59 (24 Dec, found while testing WO24's cure for taking from coarse
/// ground): a cell of loose soil is dug out of ground held coarse. The one above
/// it falls, and is in the world twice: 0.7 g of air goes missing in the tick it
/// breaks off, and in the next there are 1.54 kg too much. With the ground held
/// fine, the books stay exact.
#[test]
fn soil_that_falls_from_coarse_ground_is_not_doubled() {
    use fv_core::{cell::Cell, levels::Params, rad::Sky, sim::Sim, substance::SOIL, units::{celsius, Energy, Mass}, world::World};
    let mut w = World::new(16, 16, 24, 7, celsius(15));
    let soil = Cell::solid_of(SOIL, 1000, 100, celsius(15), &w.subs.clone());
    for z in 0..5 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, soil) } } }
    let mut sim = Sim::new(w, Sky::NIGHT);
    let bricks = sim.world.bricks();
    sim.enable_levels(Params::default(), &vec![true; bricks]);
    for _ in 0..5 { sim.step() }
    // Its gas is left as it was: the coarse level's.
    let was = *sim.world.get(8, 8, 3);
    let hole = Cell { substance: 0, solid: [Mass(0); 3], water: Mass(0), skin: Energy(0), solid_energy: Energy(0), ..was };
    sim.edit_kept(|w, _| w.set(8, 8, 3, hole));
    sim.bodies.dirty = true;
    let chem = was.chemical(&sim.world.subs).0 - hole.chemical(&sim.world.subs).0;
    sim.books.commands -= (was.skin.0 + was.solid_energy.0 + chem) as i128;
    sim.books.commands_mass -= (was.solid_mass().0 + was.water.0) as i128;
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "dug out, and booked");
    for t in 0..60 { sim.step(); assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{t} ticks after"); }
}

/// Bug 19 round a person (WO24, 25 Dec): they walk a metre and a half in a valley
/// with a 3.5 m/s wind and stop. Along the upwind edge of the finely held ground
/// the air empties, some 600 cells to under half and the worst to 3 % of normal
/// (2 % if they run). No fire, no building. WO24's own scene, with the wind from
/// elsewhere, is within 1 % of the limit and passes at some timings.
#[test]
fn air_stays_level_round_a_walker_in_the_wind() {
    // Every wind and pace counts (lead, 25 Dec: the bar for the fix); 10 of these
    // 12 go past 15 % that day.
    let mut bad = Vec::new();
    for wind in ["0 3500", "-2935 -1817", "-3500 0", "3000 3000", "-1010 2430", "5000 0"] {
        for pace in ["walk", "run"] {
            let sc = fv_soak::Scenario::parse(&format!("fv-soak 1\nscene valley 16 1023932\nstep 1\nwind {wind}\nbody hi19 lo0\nwalk lo31 hi1 {pace}\nstep 200\n")).unwrap();
            if let Err(f) = fv_soak::run(&sc, &fv_soak::Opts::default()) { bad.push(format!("wind {wind}, {pace}, tick {}: {} {:.90}", f.tick, f.kind, f.detail)) }
        }
    }
    assert!(bad.is_empty(), "{} of 12: {bad:#?}", bad.len());
}

/// The scene of bug 55, played to its end whatever the air does (bug 19 can stop
/// a full check before the tick that crashed, 179): no crash, he does bleed, and
/// every tick's books are exact.
#[test]
fn blood_on_ground_that_is_not_loaded_is_kept() {
    let sc = fv_soak::Scenario::parse("fv-soak 1\nscene valley 16 1023932\nstep 1\nwind -2935 -1817\nbody hi19 lo0\nwalk lo31 hi1 walk\nstep 1\nheat lo1 hi0 1 400 1\nstep 5\nheat lo1 hi1 -1 500 5\nstep 5\nwind -1010 2430\nstep 200\n").unwrap();
    let (mut spills, mut ticks) = (fv_soak::Spills::default(), 0);
    fv_soak::watch(&sc, |s, t| {
        assert_eq!((s.sim().energy_gap(), s.sim().mass_gap()), (0, 0), "tick {t}: the world's books");
        assert_eq!(s.sim().first_impossible(), None, "tick {t}");
        assert_eq!(spills.check(s.bodies()), None, "tick {t}");
        ticks = t;
    });
    assert!(ticks > 200 && spills.pours > 0, "{ticks} ticks, {spills:?}");
}

/// Bug 62 (host p2 seed 5004468): after a year's skips in a 16 m valley, one cell
/// of the ground is dug out, and the next structure check freezes the game for
/// over three minutes. It isn't that cell: far away stands a tree of the valley's
/// own, 13,407 cells (12,764 of leaves), and one `solve_piece` over it takes
/// 200 s. It needs both skips and the digging. (The soak failed no such tick
/// before 25 Dec: it had no limit. This test takes minutes while it fails.)
#[test]
fn no_tick_freezes_the_game_over_a_big_tree() {
    play("scene valley 16 43661\nstep 60\ngrow 30\nstep 5\nrot 31536000\nstep 4\nput hi27 lo2 2 1x1x1 air 15\nstep 4\n");
}

/// Bug 63 (host p7 seed 6251336): a tuft with a stone block on it and another
/// beside loses nine tenths of its air within 13 ticks of a 1.7 m/s wind, and
/// never gets it back; its water then dries into the thin air and it freezes.
/// Without wind, or without either block, it keeps its air. (Bug 25 was this in a
/// valley with no wind, and is fixed.)
#[test]
fn grass_between_stones_keeps_its_air_in_a_wind() {
    play("scene ground 8 8 8 1\nput lo0 hi1 1 3x1x3 solid:1 15\nput lo0 lo23 0 3x3x1 solid:1 5\nwind -130 -1656\nstep 200\n");
}

/// WO22 (rot): in what a campfire left of a tuft, the first microgram of microbes to
/// die left its nitrogen in humus that weighed nothing, as char had taken its place.
/// Found by the rotting-char soak, seed 7300137, before that change landed.
/// With the new burning, 500 J a tick no longer lit anything and the scene
/// tested nothing; it takes 5,000 now, and `need` says if it goes out again.
#[test]
fn humus_by_a_campfire_holds_no_more_nitrogen_than_it_weighs() {
    play("scene campfire 16 16 519701\nneed burning > 0\nrot 7862400\ngrow 91\nrot 7862400\ngrow 1\nheat hi0 hi33 -1 5000 60\nrot 3600\nrot 3600\n");
}

/// Bug 70 (host p7 seed 6351452, cut down by p7): the last milligram of a
/// boiling puddle evaporates until it is at -272.7 °C. Evaporation stops where
/// the cooled water could hold no more vapour over it, and the table of that
/// says "without limit" at 0 K: its pressure is held at -60 °C's below that,
/// and then divided by a temperature of zero. So a drop too small to pay for
/// a tick's evaporation spends all its heat, and the check lets it.
#[test]
fn a_drop_does_not_boil_itself_down_to_absolute_zero() {
    let t = fv_core::tables::tables();
    let at = |mk: i64| t.saturated_at(fv_core::units::Temperature(mk));
    assert!(at(459) <= at(213_150), "air at 0.459 K has room for {} µg of vapour a litre, at -60 °C for {}", at(459), at(213_150));
    play("scene ground 16 24 24 1023076\nput lo0 lo1 1 4x2x2 water:1000 90\nstep 40\nheat lo0 hi7 -1 400 60\nstep 3\nheat lo0 lo1 2 400 60\nstep 7\n");
}

/// Bug 71 (the same find, before it was cut down): 29 mg of water on the
/// ground, in still air at 17 °C, swings between 13 and -15 °C. It gives off
/// its heat in lumps of 1.5 J, the smallest the engine sends, and one lump is
/// 12 °C for so little water. A film like it can lose or gain about a tenth
/// of a degree a tick by radiation, and the air's warmth moves it less.
#[test]
fn a_thin_film_of_water_does_not_cool_in_jumps() {
    use fv_core::{substance::*, units::*};
    let sc = fv_soak::Scenario::parse("scene ground 8 8 8 1\nstep 1\n").unwrap();
    let mut s = fv_soak::start(sc.scene).unwrap();
    let z = s.ground(4, 4).max(0) as usize + 1;
    let subs = table();
    let c = s.sim_mut().world.get_mut(4, 4, z);
    assert!(c.substance == NONE && c.water.0 == 0);
    c.water = Mass(29_000);
    c.set_temperature(celsius(15), &subs);
    let mut last = 15.0;
    for tick in 1..=400 {
        s.step(1);
        let c = s.sim().world.get(4, 4, z);
        if c.water.0 < 20_000 { break }
        let now = c.solid_temperature(&subs).celsius_f64();
        assert!((now - last).abs() < 2.0, "tick {tick}: {} mg of water went from {last:.1} to {now:.1} °C in a twentieth of a second, in air at {:.1} °C", c.water.0 / 1000, c.gas_temperature().celsius_f64());
        last = now;
    }
}

/// Bug 73 (host p2 seed 5006755, after bug 58's fix): two twigs fallen from a
/// birch. One is wedged in a narrow place, 12 to 24 mm into the ground; it
/// has been pushed out 60 times, the most a piece may be (`PUSH_CAP`), so it
/// was left there and never lay still. The other lay on it, waited its 32
/// ticks for it to move off, and fell asleep 26 mm into it. Now the upper of
/// two so stuck is moved clear of the other, and both come to rest (`part`).
#[test]
fn a_twig_does_not_fall_asleep_in_one_stuck_under_it() {
    play(r#"
scene ground 8 24 24 804638
rot 3600
step 4
rot 3600
step 2
plant hi34 hi14 birch
grow 365
step 4
plant lo40 lo15 hazel
step 3
step 200
step 2
wind 2397 72
step 2
rot 7862400
grow 91
step 5
rot 7862400
grow 91
grow 365
step 2
grow 30
step 1
step 20
step 3
plant hi5 lo0 hazel
step 3
rot 604800
step 3
rot 7862400
grow 91
step 2
rot 7862400
grow 91
heat lo37 hi1 -1 500 60
body hi1 hi30
step 4
step 20
step 1
plant lo32 hi37 spruce
step 3
body hi3 lo3
step 3
grow 365
step 5
wind 1256 -2424
body lo22 lo0
step 200
"#);
}

/// The dearest of a scene's last `n` ticks takes at most three times the CPU
/// time of the middle one: against its own neighbours, so that a slow host
/// slows both. Only this scene's CPU time counts: it runs in a thread pool of
/// its own, and a tick's time is the sum of those threads' own CPU clocks, so
/// other tests run beside it, or a busy machine, don't make one tick read dear.
/// (The whole process's time failed these twice on a busy machine on 31 Dec;
/// quiet runs read 2.2 to 2.5.)
fn no_tick_stands_out(scene: &str, n: usize) {
    let sc = fv_soak::Scenario::parse(scene).unwrap();
    let pool = rayon::ThreadPoolBuilder::new().build().unwrap();
    // The pool's threads' own CPU time, µs (the scene runs on them alone).
    let cpu_us = || -> u64 {
        pool.broadcast(|_| {
            let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
            assert_eq!(unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) }, 0);
            t.tv_sec as u64 * 1_000_000 + t.tv_nsec as u64 / 1_000
        }).iter().sum()
    };
    let mut took = Vec::new();
    let mut last = cpu_us();
    pool.install(|| fv_soak::watch(&sc, |_, tick| { let now = cpu_us(); took.push(((now - last) / 1_000, tick)); last = now }));
    let mut took = took.split_off(took.len() - n);
    took.sort_unstable();
    let (middle, (most, tick)) = (took[n / 2].0, took[n - 1]);
    assert!(most <= 3 * middle, "tick {tick} took {most} ms of its threads' CPU time, the middle one of these {n} took {middle}");
}

/// Bug 72 (host p9 seed 7501117): the tick in which a fallen tree of 9,674 cells
/// goes to sleep takes 5 to 9 s. What it lies on is worked out exactly for each
/// of its cells against every top under the whole tree, however far apart.
#[test]
fn a_fallen_tree_goes_to_sleep_without_a_long_tick() {
    no_tick_stands_out("scene valley 16 587189
rot 7862400
grow 91
step 1
step 5
step 4
rot 7862400
grow 91
step 5
step 1
plant lo1 lo3 oak
step 2
rot 3600
step 2
put lo40 hi1 -2 2x3x3 solid:3 99
step 5
step 2
put lo24 lo37 -2 2x2x3 solid:10 15
step 5
step 26", 16);
}

/// Bug 75 (host p9 seed 6900559): while a fallen tree of some 5,700 cells still
/// moves on the ground, a tick takes up to 5 s, nearly all of it Rapier's
/// contacts between the ground and a tree with a box for every cell.
#[test]
fn a_tree_that_rolls_on_the_ground_has_no_long_ticks() {
    no_tick_stands_out("scene valley 8 377889
put lo33 lo53 0 2x5x1 solid:2 15
put lo13 lo45 0 2x2x1 solid:5 15
put lo8 lo25 0 1x1x3 solid:2 15
step 5
put lo10 lo58 0 1x1x8 solid:1 30
step 5
put lo31 lo6 0 1x1x6 solid:1 30
step 1
put lo27 lo4 0 6x3x1 solid:6 30
put lo21 lo35 0 4x6x1 solid:2 15
put lo41 lo58 0 2x3x1 solid:1 30
step 6
put lo3 lo9 0 1x1x7 solid:5 15
step 62", 40);
}

/// Bug 79 (host p7 seed 6503104, after the speed fix for 72 and 75): twelve
/// pieces come loose at once, 13,683 cells of trees and slabs, and each tick
/// then takes 3 to 10 s, for as long as they lie against each other: every
/// touching pair of their cells is worked out exactly (`contacts_open`).
#[test]
fn trees_lying_against_each_other_have_no_long_ticks() {
    no_tick_stands_out("scene valley 8 859037
put lo60 lo26 0 3x1x2 solid:1 15
put lo50 lo72 0 6x6x1 solid:1 15
put lo59 lo11 0 4x6x1 solid:2 30
step 9
put lo60 lo25 0 6x2x1 solid:6 15
step 40", 20);
}

/// Bug 82 (host p9 seed 7401818): the last 78 mg of a birch twig, char and ash,
/// glows hotter and hotter, past 2,700 °C, in still air at 18 °C. It burns
/// about 0.4 mg of char a second and sheds next to none of the heat. Charcoal
/// glows at 700 to 1,100 °C in still air; 1,500 is well past any of it.
#[test]
fn a_glowing_scrap_of_twig_sheds_its_heat() {
    use fv_core::{ledger::Books, substance::*, units::*};
    let mut s = fv_soak::start(fv_soak::Scene::Ground { nx: 8, ny: 8, nz: 8, seed: 1 }).unwrap();
    let subs = table();
    let z = s.ground(4, 4).max(0) as usize + 1;
    let mut c = *s.sim().world.get(4, 4, z);
    c.substance = KINDLING;
    c.solid = [Mass(0), Mass(68_000), Mass(10_000)];
    c.set_temperature(celsius(700), &subs);
    c.lit = true;
    c.front = u16::MAX;
    s.sim_mut().world.set(4, 4, z, c);
    s.sim_mut().books = Books::open(&s.sim().world);
    for tick in 1..=600 {
        s.step(1);
        let c = s.sim().world.get(4, 4, z);
        if c.substance != KINDLING || !c.has_solid() { return }
        let t = c.surface_temperature(&subs).celsius_f64();
        assert!(t < 1_500.0, "tick {tick}: {t:.0} °C, {} mg of char left, in air at {:.0} °C", c.solid[1].0 / 1000, c.gas_temperature().celsius_f64());
    }
}

/// Bug 85: the sun on a meadow's thin upper leaves is taken for a fire. A cell
/// there can hold 48 mg of grass, so one packet of sunlight warms it 12 °C;
/// fuel over 20 °C above the air and still warming wakes the ground round it
/// (`levels::RISE_ABOVE_AMBIENT`, set to be out of the sun's reach). With one
/// young birch and nothing else going on, up to 80 blocks wake where one
/// should. Six quiet seconds in the sun, three valleys.
/// (Fixed: in blocks held at 40 cm, straw took the sun's heat and gave the air
/// none, so it warmed without end: `Levels::thin_heat`.)
#[test]
fn sunlight_alone_wakes_no_meadow() {
    use fv_core::levels::WHY_HEAT;
    for seed in [12_345, 777, 99] {
        let sc = fv_soak::Scenario::parse(&format!("fv-soak 1\nneed bodies.slept > 0\nscene valley 8 {seed}\nplant lo16 hi20 birch\ngrow 91\nstep 120\n")).unwrap();
        fv_soak::watch(&sc, |s, tick| {
            let l = s.sim().levels.as_deref().unwrap();
            let hot = l.why.iter().filter(|(_, y)| y & WHY_HEAT != 0).count();
            assert_eq!(hot, 0, "valley {seed}, tick {tick}: {hot} blocks woken by heat with no fire, {} awake", l.is_coarse.len() - l.coarse_bricks());
        });
    }
}

/// Bug 85, what 0e25fab leaves: in still air the sun still wakes a block of
/// meadow now and then. A wisp of 48 mg of last year's grass takes two or three
/// packets of sunlight in a row, each worth about 12 °C, and is over 20 °C above
/// the air before it can shed them. Before that fix 23 of 24 new valleys woke,
/// after it 4, all with no wind; the last two scenes are of them, and have slept
/// on since plants root deeper (`25d3d87`). The first, of 28 Dec, wakes at tick 72.
#[test]
fn sunlight_in_still_air_wakes_no_meadow() {
    use fv_core::levels::WHY_HEAT;
    for (scene, ticks) in [("scene valley 12 45079\nplant lo12 hi29 birch\ngrow 182\n", 100), ("scene valley 12 87109\nplant lo45 hi31 birch\ngrow 182\n", 60), ("scene valley 10 79190\nplant lo38 hi18 oak\ngrow 91\n", 120)] {
        let sc = fv_soak::Scenario::parse(&format!("fv-soak 1\n{scene}wind 0 0\nstep {ticks}\n")).unwrap();
        fv_soak::watch(&sc, |s, tick| {
            let hot = s.sim().levels.as_deref().unwrap().why.iter().filter(|(_, y)| y & WHY_HEAT != 0).count();
            assert_eq!(hot, 0, "{scene}tick {tick}: {hot} blocks woken by heat with no fire");
        });
    }
}

/// Bug 85 again, in the open: one packet of sunlight warms a 100 mg scrap of
/// grass or leaf by about 10 °C in a tick, and it cools again in a second or
/// so. The same scrap laid down a tick later goes its own way, 6 to 11 °C apart. CI's soak seeds 22200002, 22200012 and 22200013.
#[test]
fn a_light_scrap_in_the_sun_warms_smoothly() {
    use fv_soak::meta::{check_placement, Placement};
    let bad: Vec<String> = ["8 191835 0 2 4 4 2 60 100", "24 300101 20 1 5 3 2 60 100", "8 933372 3 3 4 4 1 60 100"].iter()
        .filter_map(|p| check_placement(&Placement::parse(&format!("meta-place {p}")).unwrap()).err()).collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Bare level soil (its top cell's height given) with a stone slab, 12 × 12 and
/// four thick, over its middle: lying flat, part of the ground, or come down
/// across a low ridge, where it leans as a loose piece, asleep. `slab` false:
/// the same without it.
fn soil_with_slab(ridge: bool, slab: bool) -> (fv_wasm::sandbox::Sandbox, i32) {
    use fv_core::substance::STONE;
    let mut s = fv_wasm::sandbox::Sandbox::new("ground", 32, 32, 16, 5).unwrap_or_else(|_| panic!("no scene"));
    let top = s.ground(16, 16);
    let _ = s.put_box(4, 4, top, 27, 27, top, "air", 0, false, 0, 15.0);
    s.step(12);
    let z = s.ground(16, 16);
    assert_eq!(z, top - 1, "the grass is off");
    if ridge { let _ = s.put_box(10, 10, z + 1, 10, 21, z + 2, "solid", STONE, true, 0, 15.0); }
    s.step(12);
    if slab { let up = if ridge { 2 } else { 0 }; let _ = s.put_box(10, 10, z + 1 + up, 21, 21, z + 4 + up, "solid", STONE, true, 0, 15.0); }
    s.step(160);
    assert_eq!(s.sim().bodies.pieces.iter().any(|p| p.asleep.is_some()), ridge && slab, "a loose slab asleep on the ridge, and only there");
    (s, z)
}

/// Bug 88: stone that lies loose casts no shade. A slab that came down across a
/// low ridge leans there as a loose piece, asleep. Light passes straight through
/// it: the soil under its middle gets as much as open ground does. The same slab
/// lying flat, part of the ground, shades it. (Found on a stone box put up in a
/// valley's meadow, which tipped over and lay there without a shadow.)
#[test]
fn stone_lying_loose_casts_shade() {
    // Light on the soil under the slab's middle over three seconds.
    let light = |ridge: bool, slab: bool| {
        let (mut s, z) = soil_with_slab(ridge, slab);
        let mut sum = 0i64;
        for _ in 0..60 {
            s.step(1);
            for y in 14..18 { for x in 15..18 {
                let i = s.sim().world.try_idx(x, y, z as usize).unwrap();
                sum += s.sim().light.incident[i].iter().sum::<i64>();
            } }
        }
        sum as f64
    };
    let share = |ridge| { let open = light(ridge, false); assert!(open > 0.0, "the sun is up"); light(ridge, true) / open };
    let flat = share(false);
    assert!(flat < 0.1, "a slab lying flat on the soil shades it: {:.0} % of the light", flat * 100.0);
    let lying = share(true);
    assert!(lying < 0.5, "{:.0} % of the light comes through a 40 cm slab of loose stone ({:.0} % through one that is part of the ground)", lying * 100.0, flat * 100.0);
}

/// Bug 88 again: the wind blows through loose stone as if it weren't there.
#[test]
fn wind_does_not_blow_through_loose_stone() {
    // The mean speed of the air (mm/s, along the wind) in the blocks (two cells
    // a side) that lie wholly inside the slab, near its middle. `slab` false: in
    // the flat one's, without it.
    let speed = |ridge: bool, slab: bool| {
        let (mut s, z) = soil_with_slab(ridge, slab);
        s.set_wind(3_000, 0);
        s.step(200);
        let f = &s.sim().flow;
        let stone: std::collections::BTreeSet<[usize; 3]> = if ridge { s.sim().bodies.sleeping_cells() } else { (10..22).flat_map(|x| (10..22).flat_map(move |y| (1..5).map(move |k| [x, y, (z + k) as usize]))).collect() };
        let whole = |q: &[usize; 3]| q.iter().all(|v| v % 2 == 0) && (0..8).all(|k| stone.contains(&[q[0] + (k & 1), q[1] + (k >> 1 & 1), q[2] + (k >> 2)]));
        let v: Vec<f64> = stone.iter().filter(|q| (13..18).contains(&q[0]) && (13..18).contains(&q[1]) && whole(q)).map(|q| f.vel[q[0] / 2 + f.cx * (q[1] / 2 + f.cy * (q[2] / 2))][0].abs() as f64).collect();
        assert!(v.len() >= 4, "{} blocks wholly in the slab", v.len());
        v.iter().sum::<f64>() / v.len() as f64
    };
    let (open, flat) = (speed(false, false), speed(false, true));
    assert!(open > 100.0 && flat < 0.1 * open, "a slab that is part of the ground stops the wind: {flat:.0} mm/s in it, {open:.0} without it");
    let loose = speed(true, true);
    assert!(loose < 0.1 * open, "the air moves at {loose:.0} mm/s inside a loose slab of stone (open ground {open:.0}, one that is part of the ground {flat:.0})");
}

/// Bug 88 again: rain falls through loose stone and wets the soil under it.
#[test]
fn rain_does_not_fall_through_loose_stone() {
    let under = |ridge: bool, slab: bool| {
        let (s, z) = soil_with_slab(ridge, slab);
        let w = &s.sim().world;
        let cols = fv_plants::grass::columns(w);
        // 10 mm on the columns over the slab's middle: what the soil there takes.
        cols.iter().filter(|c| (14..18).contains(&c.x) && (14..18).contains(&c.y))
            .flat_map(|c| fv_plants::grass::rain_lands(w, c, 10_000)).filter(|(p, _)| p[2] <= z as usize).map(|(_, m)| m).sum::<i64>() as f64
    };
    let (open, flat) = (under(false, false), under(false, true));
    assert!(open > 0.0 && flat < 0.1 * open, "a slab that is part of the ground keeps the rain off: {flat} µg of {open}");
    let loose = under(true, true);
    assert!(loose < 0.5 * open, "{:.0} % of the rain wets the soil under a loose slab of stone ({:.0} % under one that is part of the ground)", 100.0 * loose / open, 100.0 * flat / open);
}

/// Lets go of what blocks of 10 cm on a stone floor four blocks thick stand loose on it, and
/// returns the world, and the cells of a block.
fn on_a_stone_floor(dims: [usize; 3], blocks: &[[usize; 3]]) -> (fv_core::sim::Sim, Vec<[usize; 3]>) {
    use fv_core::{cell::Cell, substance::STONE, units::celsius, substance::CELL_MM};
    let k = 100 / CELL_MM as usize;
    let mut w = fv_core::world::World::new(dims[0] * k, dims[1] * k, dims[2] * k, 1, celsius(18));
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &w.subs.clone());
    for z in 0..4 * k { for y in 0..dims[1] * k { for x in 0..dims[0] * k { w.set(x, y, z, stone) } } }
    let cells: Vec<[usize; 3]> = blocks.iter().flat_map(|c| (0..k * k * k).map(move |i| [c[0] * k + i % k, c[1] * k + i / k % k, c[2] * k + i / k / k])).collect();
    for q in &cells { w.set(q[0], q[1], q[2], stone) }
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    (fv_core::sim::Sim::new(w, fv_core::rad::Sky::NIGHT), cells)
}

/// Bug 90: a stone slab with a little hung out near its top topples, and lies on two edges, its
/// foot and the inner edge of what hangs out. It sinks 6 mm and is raised out again (`push_out`),
/// tick after tick for a second or more. Rapier gives its solver four points of what touches,
/// counting any within 2 cm; one of the four hovers 14 mm up, so one end of the loaded edge is
/// held at a time. (Store, wip/wo24/felled-tree-2026-12-27.md: the proof, and a cure to finish.)
#[test]
fn a_toppled_slab_lies_still() {
    let slab: Vec<[usize; 3]> = (5..21).flat_map(|z| (4..12).flat_map(move |y| (10..=if z >= 17 { 11 } else { 10 }).map(move |x| [x, y, z]))).collect();
    let (mut s, _) = on_a_stone_floor([40, 16, 30], &slab);
    let mut last = 0;
    for tick in 0..160 { s.step(); if s.bodies.in_flight() { last = tick } }
    let n = s.bodies.pushed_out;
    eprintln!("slab: awake till tick {last}, raised out of the ground {n} times");
    assert!(last < 150, "it came to rest");
    assert!(n <= 12, "raised out of the ground {n} times before it lay still");
}

/// Bug 92: a stone table with one leg on the ground past the world's side. The solver's ground
/// goes on there; the rule for what holds a piece (`exact_support`) looks only inside, sees one
/// leg, and tips the table, again and again. (A felled tree that lay so never came to rest.)
#[test]
fn a_table_with_a_leg_past_the_side_is_not_tipped() {
    let table: Vec<[usize; 3]> = (0..9).flat_map(|x| (8..11).flat_map(move |y| (4..7).map(move |z| [x, y, z]))).filter(|c| c[2] == 6 || c[0] == 0 || c[0] == 8).collect();
    let rests = |past: f32| {
        let (mut s, cells) = on_a_stone_floor([20, 20, 16], &table);
        let mut t = Default::default();
        s.bodies.detach(&mut s.world, &cells, &mut t);
        s.books.record(&t);
        let h = s.bodies.pieces[0].handle;
        let b = &mut s.bodies.physics.bodies[h];
        let at = b.translation() - fv_core::bodies::Vector::new(past, 0.0, 0.0);
        b.set_translation(at, true);
        let mut last = 0;
        for tick in 0..300 { s.step(); if s.bodies.in_flight() { last = tick } }
        eprintln!("table {past} m past the side: awake till tick {last}, tipped {} times; {} left the world", s.bodies.tipped, s.bodies.left);
        (last, s.bodies.tipped)
    };
    let (awake, tips) = rests(0.0);
    assert!(awake < 60 && tips == 0, "inside the world it rests: awake till tick {awake}, tipped {tips} times");
    let (awake, tips) = rests(0.3);
    assert!(awake < 60 && tips == 0, "one leg past the side: awake till tick {awake}, tipped {tips} times");
}

/// Bug 91 (WO27's scene): a wooden wall falls onto a wooden slab in a pit, and
/// for a few ticks as it lands each takes 20 to 30 s of CPU time, most of it the
/// exact check of whether a resting piece balances. Cut short before the air in
/// the pit drifts (tick 31).
#[test]
fn a_wall_landing_on_a_slab_does_not_stall() {
    play("scene valley 8 377889\nneed bodies.pieces > 0\nput lo18 lo18 -10 14x14x6 solid:1 15\nput lo18 lo18 -4 14x14x20 air 15\nput lo18 lo18 16 14x14x20 air 15\nput lo18 lo32 -10 14x14x6 solid:1 15\nput lo18 lo32 -4 14x14x20 air 15\nput lo18 lo32 16 14x14x20 air 15\nput lo32 lo18 -10 14x14x6 solid:1 15\nput lo32 lo18 -4 14x14x20 air 15\nput lo32 lo18 16 14x14x20 air 15\nput lo32 lo32 -10 14x14x6 solid:1 15\nput lo32 lo32 -4 14x14x20 air 15\nput lo32 lo32 16 14x14x20 air 15\nstep 5\nput lo20 lo20 -3 24x24x2 solid:5 15\nput lo22 lo30 0 20x2x20 solid:5 15\nstep 16\n");
}

/// Bug 93 (host p9 seed 6404414): one fallen leaf asleep at the foot of a
/// young tree in the corner of the box. The stem beside it is alight, so the leaf is
/// to go into the grid to burn, but a stem has grown in its place and the
/// nearest free place with something under it is four steps off, one more than
/// it may go (`APART_REACH`). It lies there and can't burn. Passes since
/// `25d3d87`, as plants grow otherwise there, not because this is cured: the
/// kindling below finds room since hot pieces push grass aside on every side.
/// (Leaves are laid at the foot of the tree and heated there. Before, a
/// runner broke them off it, as he stood on its leaves; people stand on the
/// ground now, and none came loose.)
#[test]
fn a_leaf_at_the_foot_of_a_burning_young_tree_finds_room() {
    // (Not `play`: grass here is below freezing long before, bug 11.)
    let sc = fv_soak::Scenario::parse("scene ground 32 16 16 280268\nbody lo23 lo21\nstep 1\nput hi6 hi1 2 1x2x3 solid:7 99\nplant hi0 hi1 birch\nrot 7862400\ngrow 91\nstep 2\nrot 7862400\ngrow 91\nstep 1\nstep 20\nstep 3\nheat lo0 hi0 0 400 1\nstep 200\nplant hi0 lo20 birch\nstep 2\nrot 7862400\ngrow 91\nstep 2\nheat hi0 lo16 0 400 20\nstep 2\nstep 20\nstep 3\nrot 7862400\ngrow 91\nplant hi1 hi1 spruce\nstep 5\ngrow 365\nrot 3600\nstep 3\nwalk hi1 lo40 run\nstep 2\nstep 60\nput hi2 hi0 4 2x2x1 solid:4 15\nstep 60\nstep 4\nrot 7862400\ngrow 91\nrot 7862400\nheat hi2 hi0 2 400 60\n").unwrap();
    let (mut slept, mut burnt, mut failed) = (0, 0, 0);
    fv_soak::watch(&sc, |s, _| { let b = &s.sim().bodies; slept = b.slept + b.unfit_slept; burnt = b.heat_snaps; failed = b.heat_snap_failed; });
    assert!(slept > 0, "no leaf fell asleep: the scene no longer tests this");
    assert!(burnt > 0, "no sleeping leaf caught fire: the scene no longer tests this");
    assert_eq!(failed, 0, "a hot sleeping leaf found no room to burn");
}

/// Bug 93 again (host p4 seed 7104251): two cells of kindling dropped on an
/// oak seedling in the corner of the box, its leaves and the grass alight. A
/// block is never put where a living stem stands, nor is the stem pushed
/// aside as grass is, so the kindling finds no place in the grid and can't burn. Wood does the
/// same; away from the corner there is room. (The seedling is heated for 20
/// ticks: since the new burning, 6ec5de4a, the seed's one tick no longer
/// lights it, the kindling lands on it cold and nothing tested bug 93.)
#[test]
fn kindling_dropped_on_a_burning_seedling_finds_room() {
    play("scene campfire 16 16 1012363\nplant lo22 lo0 oak\nheat hi0 lo1 0 400 20\nput lo28 lo0 2 2x2x1 solid:10 5\nneed bodies.heat_snap_tries > 0\nstep 25\n");
}

/// Bug 63's cause (host p4 seed 7104430): stone splits a block of 2x2x2 cells,
/// which the flow is solved on, into two open parts that meet only along an
/// edge. The solve balances the block as a whole, so in a wind one part is emptied into the other: here
/// from 1.2 to under 0.01 g/l in the lee of a wall still falling. The same
/// stones one cell further along lie across two blocks and keep their air.
#[test]
fn a_niche_between_blocks_keeps_its_air_in_a_wind() {
    let thinnest = |y: usize| {
        let sc = fv_soak::Scenario::parse(&format!("scene ground 24 24 14 1\nwind 128 -2661\nput lo12 lo{y} 0 2x1x3 solid:1 15\nput lo14 lo{y} 0 1x1x7 solid:1 15\nstep 15\nput lo12 lo{} 3 4x2x3 solid:1 15\nstep 8\n", y + 1)).unwrap();
        let mut low = i64::MAX;
        fv_soak::watch(&sc, |s, _| {
            let w = &s.sim().world;
            low = w.cells.iter().filter(|c| c.substance == 0 && c.water.0 == 0).map(|c| c.gas_mass().0 / 1_000).fold(low, i64::min);
        });
        low
    };
    let [split, whole] = [12, 13].map(thinnest);
    assert!(whole > 1_000, "across two blocks: {whole} mg in a cell of open air");
    assert!(split > 1_000, "in one block: {split} mg in a cell of open air");
}

/// Bug 35's smaller half (host p9 seed 6404779, 29 µg at 637 °C): the last
/// drop of a puddle that boils dry reads up to 9,000 °C for a tick. Of 200 heated
/// puddles 43 end too hot. The patch waiting for bug 35 cures 40 of them, but
/// not these.
#[test]
fn the_last_drop_of_a_boiled_puddle_is_not_overheated() {
    let mut hot = Vec::new();
    for (what, scene) in [
        ("25 µg", "scene ground 8 8 10 83553\nput lo7 lo6 0 2x1x2 water:100 36\nheat lo7 lo6 1 262 120\n"),
        ("30 µg", "scene ground 8 8 10 87952\nput lo1 lo2 0 1x2x2 water:300 50\nheat lo1 lo2 1 283 120\n"),
        ("1 µg", "scene ground 8 8 10 85748\nput lo6 lo6 2 1x2x1 water:1000 47\nheat lo6 lo6 2 312 120\n"),
    ] {
        let mut worst = 0.0f64;
        fv_soak::watch(&fv_soak::Scenario::parse(scene).unwrap(), |s, _| {
            let w = &s.sim().world;
            for c in w.cells.iter().filter(|c| c.substance == 0 && c.water.0 > 0) { worst = worst.max(c.surface_temperature(&w.subs).celsius_f64()) }
        });
        if worst > 374.0 { hot.push(format!("the scene that leaves {what}: water at {worst:.0} °C")) }
    }
    assert!(hot.is_empty(), "{hot:#?}");
}

/// Bug 94: moss put down at 30 °C on a 15 °C day, or grass at 90 °C, sets
/// itself alight with no fire anywhere. The share of a tuft a flame front has reached
/// is taken from the heat it holds above the air (`front_held`), as if that
/// had all come in at one side; in fuel warm right through no part of it is near
/// ignition (300 °C). Lying in the open air for two seconds, none may catch.
#[test]
fn warm_moss_and_grass_do_not_set_themselves_alight() {
    let mut alight = Vec::new();
    for (what, substance, celsius) in [("moss", 11, 30), ("moss", 11, 60), ("grass", 3, 90)] {
        let sc = fv_soak::Scenario::parse(&format!("scene ground 16 16 12 1\nput lo7 lo7 0 3x3x2 solid:{substance} {celsius}\nstep 40\n")).unwrap();
        let mut lit = 0;
        fv_soak::watch(&sc, |s, _| lit = lit.max(s.sim().world.cells.iter().filter(|c| c.lit).count()));
        if lit > 0 { alight.push(format!("{what} at {celsius} °C: {lit} cells alight")) }
    }
    assert!(alight.is_empty(), "{alight:#?}");
}

/// Bug 94 seen by the soak (host p7 seed 6254930): grass at 90 °C dropped into
/// a lake counts as alight, still does on the lake's bed, and so is to be put into the
/// grid to burn, where there is nothing but water.
#[test]
fn warm_grass_on_a_lake_bed_is_not_alight() {
    play("scene valley 8 136124\nneed bodies.pieces > 0\nput hi0 lo0 3 2x3x3 solid:3 90\nheat lo0 hi0 -1 400 60\n");
}

/// Bug 47, still there (host p6 seed 6105341): ordinary blocks at 15 to 30 °C in a
/// valley with a wind and no fire. The tick the ground round one turns fine, the 9 mg of air in
/// its stone's pores is at 4,077 °C. The fix for bug 69 only moved the first
/// scene (`stone_air_stays_cool_when_its_ground_turns_fine`) past the fault;
/// this one is the same, to the degree, before and after it.
#[test]
fn stone_air_stays_cool_when_its_ground_turns_fine_in_a_wind() {
    play("scene valley 8 483895\nput lo56 lo48 0 1x3x3 solid:1 15\nstep 10\nput lo10 lo68 0 3x1x2 solid:1 15\nstep 8\nput lo59 lo57 0 1x1x4 solid:5 15\nput lo25 lo10 0 3x6x1 solid:1 15\nstep 10\nput lo30 lo50 0 5x5x1 solid:6 15\nstep 8\nput lo15 lo5 0 4x4x1 solid:2 30\nstep 3\nput lo45 lo36 0 6x1x5 solid:5 15\nstep 20\nwind 377 -732\nstep 80\nwind 2879 2654\nstep 78\n");
}

/// Bug 96 (host aggrnull seed 7800616): a valley saved in the few ticks after
/// new ground went into fine detail plays on differently once loaded. The
/// level bricks just added stand last until they are next sorted, and a
/// loaded world has them sorted; and the coarse flow's key (what the wind's
/// shut box sides and exposure are worked out from, at the coarse step's
/// start) wasn't saved while they had none, so the window's wind saw no shut
/// sides after the load. The gas moved at the edges of the fine detail then
/// differs a tick later. A second player joins from a save too.
#[test]
fn a_valley_saved_just_after_ground_is_refined_plays_on_the_same() {
    play("scene valley 12 956248\nstep 1\nstep 1\nstep 2\nstep 4\nstep 5\nstep 2\nstep 3\nstep 3\nbody hi30 lo1\nheat lo0 lo27 -1 500 20\n");
}

/// Bug 96 again, as a friend joining sees it: a join (a save, then a load) at
/// each of the six ticks from the one new level bricks join (out of key
/// order until the coarse step's end), each played 100 ticks beside the
/// running world, the same bit for bit (hash and state digest) every tick.
#[test]
fn joins_just_after_ground_is_refined_play_on_the_same() {
    for text in ["scene valley 8 47652\nplant lo38 lo19 spruce\nheat hi40 hi1 2 500 1\n", "scene valley 12 956248\nstep 1\nstep 1\nstep 2\nstep 4\nstep 5\nstep 2\nstep 3\nstep 3\nbody hi30 lo1\nheat lo0 lo27 -1 500 20\n"] {
        let mut sc = fv_soak::Scenario::parse(text).unwrap();
        let last = sc.ticks();
        sc.actions.push(fv_soak::Action::Step(110));
        let unsorted = |s: &fv_wasm::sandbox::Sandbox| s.sim().levels.as_ref().is_some_and(|l| l.slots.keys.windows(2).any(|p| (p[0][2], p[0][1], p[0][0]) > (p[1][2], p[1][1], p[1][0])));
        let (mut refined, mut joins, mut done) = (None, Vec::<(u64, fv_wasm::sandbox::Sandbox)>::new(), 0);
        fv_soak::watch(&sc, |s, k| {
            for (from, j) in joins.iter_mut() {
                j.step(1);
                assert_eq!((j.hash(), j.digest()), (s.hash(), s.digest()), "{text}: joined at tick {from}, {} ticks on", k - *from);
            }
            done += joins.iter().filter(|(from, _)| k - from == 100).count();
            joins.retain(|(from, _)| k - from < 100);
            // (Only once the scene's held flames are over: a joined copy is stepped alone.)
            if refined.is_none() && k >= last && unsorted(s) { refined = Some(k) }
            let Some(r) = refined else { return };
            if k > r + 5 { return }
            let j = fv_wasm::sandbox::Sandbox::load_bytes(&s.save_bytes().unwrap()).unwrap();
            if k == r { assert!(!unsorted(&j), "{text}: a load sorts the level bricks") }
            assert_eq!((j.hash(), j.digest()), (s.hash(), s.digest()), "{text}: joined at tick {k}, at the load");
            joins.push((k, j));
        });
        assert_eq!(done, 6, "{text}: six joins played 100 ticks (new level bricks first out of order at {refined:?})");
    }
}

/// Bug 93 again (host aggrnull seed 7900648): a cell of loose soil asleep in the
/// place of buried kindling, burning grass beside it. It finds no place in the grid.
/// Passes since `6aa1777`, which changed how things fall, not this: the soil lands
/// elsewhere. 500 variations found no new scene (28 Dec). The bug is still open, in
/// the two tests above.
#[test]
fn soil_lying_in_kindling_by_burning_grass_finds_room() {
    play("scene ground 24 16 16 836389\nbody hi13 lo0\nput lo40 hi1 -2 1x4x1 solid:10 40\nbody lo2 lo28\nbody hi0 lo37\nstep 1\nput hi1 hi1 2 2x2x1 solid:3 99\nstep 100\n");
}

/// Bug 97 (the lead's helper, 28 Dec): a generated world stepped without its
/// levels panics on its first tick (`sleep.rs`, index 4294967295 of 0). None of
/// its bricks is held, and the structure check lets a cell in one of them go.
/// The page always has levels, so only native tools can meet this.
#[test]
fn a_generated_world_without_levels_steps() {
    use fv_core::{gen::{Edits, Generator, Params as GenParams}, rad::Sky, sim::Sim};
    let g = Generator::new(7, GenParams::default());
    let w = g.pool(Edits::new(), [(g.params().valley_x / 8) as i32, 20, 0], [32, 32, 32], (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    for _ in 0..3 { sim.step() }
}

/// Bug 98 (host p5 seed 7202416): a valley saved while level bricks wait to be
/// refined (`Levels::refine_soon`: here a loose piece found in them after a
/// week's growth) forgets them. The running world refines all three at the next coarse
/// step, the loaded one a single one within a second, and the two stay different.
/// (The scene's 500 W heater is off since soil gets poorer with depth: beside it
/// the air went first, bug 19, see `valley_air_vanishes_beside_a_heater_in_a_wind`.
/// With the cure undone this still fails, at the load.)
#[test]
fn a_valley_saved_with_bricks_waiting_to_be_refined_plays_on_the_same() {
    play(WAITING_BRICKS);
}

/// The scene of bug 98's tests.
const WAITING_BRICKS: &str = "scene valley 12 892862\nrot 3600\nstep 1\nstep 2\ngrow 1\nstep 1\nstep 3\nstep 1\nbody hi1 hi1\nstep 3\nstep 5\nwind -24 1666\nheat lo13 hi33 2 250 200\nstep 1\nstep 2\nstep 3\ngrow 91\nstep 2\nstep 5\nput lo1 hi0 -2 3x4x3 solid:10 5\nput hi18 lo30 1 1x3x1 solid:1 300\nstep 1\nbody lo1 hi4\nstep 5\nrot 7862400\ngrow 91\nstep 1\nstep 60\nheat lo12 lo4 2 250 5\nstep 3\nplant lo23 lo0 birch\nstep 4\nstep 20\nstep 3\nwind 401 -2692\nstep 2\ngrow 30\nstep 4\nrot 3600\nstep 2\nplant hi0 lo18 oak\ngrow 7\n";

/// Bug 98 whatever the air does on the way: the same scene, its open air not
/// judged (the test above does that, and can stop on thin air, bug 19, before
/// it comes to the save), and saved at the first tick that leaves
/// level bricks waiting: the loaded world stays the running one's, tick by tick.
#[test]
fn bricks_waiting_to_be_refined_come_through_a_save() {
    let sc = fv_soak::Scenario::parse(WAITING_BRICKS).unwrap();
    match fv_soak::plays_on_after_a_load(&sc) {
        Ok(waiting) => assert!(waiting > 0, "no level brick ever waited, so it tried nothing"),
        Err(f) => panic!("{f:#?}"),
    }
}

/// Bug 112: air packed where two detailed windows touch (`Params::split`).
/// Each window solved its own wind, over itself and one brick more, and the
/// two needn't agree about the wind between them: in a valley the first
/// cells past the plane took in 1,406 mm/s and passed on 799, and filled to
/// 189 % of their background. Windows that touch now share one wind. Here
/// one grass fire in a valley 12.8 m wide, a wind of 3 m/s from the 24th
/// tick, and windows split whenever they can be: 174 % at tick 84 before.
/// The same with one window stays within 10 %, which this test checks first.
#[test]
fn air_does_not_pack_where_two_detailed_windows_touch() {
    use fv_core::{gen::{Edits, Generator, Params as GenParams}, levels::Params, rad::Sky, sim::{Command, Scheduled, Sim}, substance::GRASS, units::Energy};
    let g = Generator::new(7, GenParams { lake_tile: 1_024, tile_margin: 256, ..GenParams::default() });
    let f = (0..400i64).map(|d| { let (x, y) = (g.params().valley_x + 30 + d, 160); [x, y, g.height(x, y) + 1] }).find(|&[x, y, z]| {
        let k = [x, y, z].map(|v| v.div_euclid(8) as i32);
        g.brick(k).cell(((z.rem_euclid(8) * 8 + y.rem_euclid(8)) * 8 + x.rem_euclid(8)) as usize).substance == GRASS
    }).expect("grass beside the river");
    let n = 16i32;
    let (x0, y0) = ((f[0] / 8) as i32 - n / 2, (f[1] / 8) as i32 - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let p = [f[0] - x0 as i64 * 8, f[1] - y0 as i64 * 8, f[2] - lo as i64 * 8].map(|v| v as usize);
    // The densest open air near its background's temperature, in ‰ of its
    // background's mass, and where; and the most windows there were.
    let run = |split: u32| {
        let w = g.pool(Edits::new(), [x0, y0, lo], [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / 8) as i32);
        let mut sim = Sim::new(w, Sky::afternoon());
        let (mut seq, mut fine) = (0, Vec::new());
        for dy in 0..4 { for dx in 0..4 {
            for t in 0..60 {
                seq += 1;
                sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: (p[0] + dx) as u16, y: (p[1] + dy) as u16, z: p[2] as u16, energy: Energy(400_000_000) } });
            }
            let k = [((p[0] + dx) / 8) as i32, ((p[1] + dy) / 8) as i32, (p[2] / 8) as i32];
            if !fine.contains(&k) { fine.push(k) }
        } }
        sim.enable_levels_gen(Params { split, ..Params::default() }, &fine);
        let (mut most, mut windows) = ((0, [0; 3], 0), 0);
        for t in 1..=85 {
            if t == 25 { sim.flow.wind_mean = [0, 3_000] }
            sim.step();
            assert_eq!((sim.energy_gap(), sim.mass_gap(), sim.first_impossible()), (0, 0, None), "tick {t}");
            let (w, l) = (&sim.world, sim.levels.as_ref().unwrap());
            windows = windows.max(l.windows.len());
            for (b, cells) in w.cells.chunks(fv_core::world::BRICK_CELLS).enumerate() {
                let (ox, oy, oz) = w.brick_origin(b);
                if l.is_coarse_key([ox / 8, oy / 8, oz / 8].map(|v| v as i32)) { continue }
                for (i, c) in cells.iter().enumerate() {
                    if c.substance != fv_core::substance::NONE || c.water.0 != 0 { continue }
                    let (x, y, z) = fv_core::world::World::local_xyz(i);
                    let at = [ox + x, oy + y, oz + z];
                    let Some(bg) = l.background_air(w, at[0], at[1], at[2]) else { continue };
                    if (c.gas_temperature().0 - bg.gas_temperature().0).abs() > fv_soak::bounds::DRIFT_NEAR_MK { continue }
                    let m = c.gas_mass().0 * 1_000 / bg.gas_mass().0.max(1);
                    if m > most.0 { most = (m, at, t) }
                }
            }
        }
        (most, windows)
    };
    let (one, w1) = run(0);
    assert!(w1 == 1 && one.0 <= 1_150, "one window: {w1} windows, densest {one:?}");
    let (split, w2) = run(99);
    assert!(w2 > 1, "the windows never split, so this tried nothing");
    assert!(split.0 <= 1_150, "air at {} ‰ of its background at {:?}, tick {} ({w2} windows; with one, {} ‰ at most)", split.0, split.1, split.2, one.0);
}

/// Bug 19 again: beside a 500 W heater in a wind, open air falls to 80 % of its
/// background around tick 296 and to under 20 % a few ticks later (at
/// [114, 24, 27]). It needs both the wind and the heater. The start of bug 98's
/// scene above with a slightly stronger wind, which fails with even soil too
/// (4e0ae198): the poorer soil only moved it.
#[test]
fn valley_air_vanishes_beside_a_heater_in_a_wind() {
    play("scene valley 12 892862\nrot 3600\nstep 1\nstep 2\ngrow 1\nstep 1\nstep 3\nstep 1\nbody hi1 hi1\nstep 3\nstep 5\nwind -60 1700\nheat lo13 hi33 2 250 200\nstep 1\nstep 2\nstep 3\ngrow 91\nstep 2\nstep 5\nput lo1 hi0 -2 3x4x3 solid:10 5\nput hi18 lo30 1 1x3x1 solid:1 300\nstep 1\nbody lo1 hi4\nstep 5\nrot 7862400\ngrow 91\nstep 1\nheat hi1 lo23 -1 500 60\nheat lo12 lo4 2 250 5\nstep 3\nplant lo23 lo0 birch\nstep 4\nstep 20\nstep 3\n");
}

/// Bug 108 (host aggrnull seed 7701240): a 900 °C stone rolls into the river. As
/// it goes into the grid its pores take 10 g of the water there, which is given
/// the stone's heat after that tick's boiling: liquid water at 881 °C for a tick.
#[test]
fn a_hot_stone_landing_in_water_holds_none_liquid() {
    play("scene valley 16 1009113\nheat lo12 hi32 -1 400 60\nstep 12\nput hi14 lo0 2 1x1x1 solid:1 900\nstep 22\n");
}

/// Bug 109 (found while tracing 108): a stone that falls among grass sleeps there,
/// and a sleeping piece trades heat only with a cell without anything solid
/// (`exchange` in bodies.rs). So at 900 °C it neither cools nor scorches the
/// grass. On bare soil it is squared up into the grid, and its glow, the air
/// and the ground take about 50 °C off its mean temperature in a minute (its
/// skin to some 430 °C, its core only 10 °C, as in a real 10 cm stone).
#[test]
fn a_hot_stone_fallen_in_grass_cools() {
    use fv_core::substance::STONE;
    // The stone's mean temperature (its heat over its capacity) and its skin,
    // after a minute: the hottest stone cell, in the grid or in a piece. And
    // the heat it lost against a hand sum over the minute: black-body loss
    // from its five open faces at its skin's temperature (its emissivity the
    // engine's) and still air's 10 W/m²K, into surroundings at 15 °C.
    let cooled = |cut: &str| {
        let sc = fv_soak::Scenario::parse(&format!("scene ground 8 8 8 1\n{cut}put lo4 lo4 3 1x1x1 solid:1 900\nstep 1200\n")).unwrap();
        let mut seen = vec![];
        let mut hand = 0.0;
        fv_soak::watch(&sc, |s, _| {
            let sim = s.sim();
            let subs = &sim.world.subs;
            let cells = sim.world.cells.iter().chain(sim.bodies.pieces.iter().flat_map(|p| p.cells.iter().map(|(_, c)| c)));
            let c = cells.filter(|c| c.substance == STONE).max_by_key(|c| c.solid_temperature(subs).0).unwrap();
            let mean = (c.skin + c.solid_energy) / c.solid_capacity(subs);
            let (ts, ta) = (c.surface_temperature(subs).0 as f64 / 1000.0, 288.15f64);
            let e = 1.0 - fv_core::rad::band_albedo(&subs[STONE as usize], fv_core::rad::IR) as f64 / fv_core::units::Fraction::ONE.0 as f64;
            let area = 5.0 * fv_core::substance::FACE_MM2 as f64 / 1e6;
            hand += (e * 5.670e-8 * (ts.powi(4) - ta.powi(4)) + 10.0 * (ts - ta)) * area * 0.05;
            seen.push((mean.celsius_f64(), c.surface_temperature(subs).celsius_f64(), (c.skin.0 + c.solid_energy.0) as f64 / 1e6, c.solid_capacity(subs).0 as f64));
        });
        let (first, last) = (seen[0], seen[seen.len() - 1]);
        (first.0 - last.0, last.1, first.2 - last.2, hand)
    };
    let (bare, bare_skin, bare_lost, bare_hand) = cooled("put lo1 lo1 0 6x6x1 air 15\n");
    eprintln!("on bare soil: {bare:.1} °C in a minute, skin at {bare_skin:.0} °C; lost {:.1} kJ, by hand {:.1} kJ", bare_lost / 1e3, bare_hand / 1e3);
    assert!(bare > 5.0, "on bare soil it cools by {bare:.1} °C in a minute (skin at {bare_skin:.0} °C)");
    let (grass, grass_skin, grass_lost, grass_hand) = cooled("");
    eprintln!("in grass: {grass:.1} °C in a minute, skin at {grass_skin:.0} °C; lost {:.1} kJ, by hand {:.1} kJ", grass_lost / 1e3, grass_hand / 1e3);
    assert!(grass > 5.0, "in grass it cools by {grass:.1} °C in a minute (skin at {grass_skin:.0} °C), on bare soil by {bare:.1} (skin at {bare_skin:.0} °C)");
    // Lying asleep in grass it radiates for itself (bug 88): what it loses
    // is the hand sum's, within a fifth (1 Jan: 109.6 kJ against 110.4).
    assert!((grass_lost / grass_hand - 1.0).abs() < 0.2, "in grass it lost {:.1} kJ in a minute, a black body and still air {:.1} kJ", grass_lost / 1e3, grass_hand / 1e3);
}

/// Bug 88: a stone at 900 °C that comes down into dry grass and lies
/// asleep there sets it alight, by its contact and its own glow; in living
/// grass it only warms it (1 Jan: the hottest blade 55 °C in a minute).
#[test]
fn a_glowing_stone_lying_in_dry_grass_sets_it_alight() {
    use fv_core::substance::GRASS;
    let burn = |dry: bool| {
        let sc = fv_soak::Scenario::parse("scene ground 8 8 8 1\nput lo4 lo4 3 1x1x1 solid:1 900\n").unwrap();
        let mut s = fv_soak::start(sc.scene).unwrap();
        s.step(1);
        if dry { for c in s.sim_mut().world.cells.iter_mut() { if c.substance == GRASS { c.water = fv_core::units::Mass(0) } } }
        for &a in &sc.actions { fv_soak::apply(&mut s, a) }
        let grass = |s: &fv_wasm::sandbox::Sandbox| s.sim().world.cells.iter().filter(|c| c.substance == GRASS).map(|c| c.solid_mass().0).sum::<i64>() as f64;
        let before = grass(&s);
        let (mut lit, mut asleep) = (0, false);
        for _ in 0..1200 {
            s.step(1);
            lit = lit.max(s.sim().world.cells.iter().filter(|c| c.lit).count());
            asleep |= s.sim().bodies.pieces.iter().any(|p| p.asleep.is_some());
        }
        assert!(asleep, "the stone came down into the grass and lay asleep there");
        (lit, 1.0 - grass(&s) / before)
    };
    let (lit, burnt) = burn(true);
    eprintln!("dry grass: {lit} cells alight at most, {:.0} % of it burnt in a minute", burnt * 100.0);
    assert!(lit > 0 && burnt > 0.1, "dry grass round a stone at 900 °C: {lit} cells alight, {:.0} % burnt", burnt * 100.0);
    let (lit, burnt) = burn(false);
    assert!(lit == 0 && burnt == 0.0, "living grass: {lit} cells alight, {:.1} % burnt", burnt * 100.0);
}

/// Bugs 88 and 109's map of where sleeping pieces lie (`World::lying`) is
/// derived, not saved: a world saved with stones asleep in grass and on bare
/// soil and loaded again builds the same map, and the next 100 ticks are the
/// same tick for tick, map and hash.
#[test]
fn the_map_of_lying_pieces_comes_back_the_same_after_a_load() {
    let sc = fv_soak::Scenario::parse("scene ground 16 16 8 7\nput lo1 lo1 0 6x6x1 air 15\nput lo2 lo2 3 1x1x1 solid:1 600\nput lo9 lo9 3 2x1x1 solid:1 300\nput lo11 lo4 4 1x2x2 solid:2 200\nstep 80\n").unwrap();
    let mut s = fv_soak::start(sc.scene).unwrap();
    for &a in &sc.actions { match a { fv_soak::Action::Step(n) => { s.step(n); } a => fv_soak::apply(&mut s, a) } }
    let asleep = s.sim().bodies.pieces.iter().filter(|p| p.asleep.is_some()).count();
    assert!(asleep >= 1 && !s.sim().world.lying.is_empty(), "stones asleep ({asleep}) and on the map ({} cells)", s.sim().world.lying.len());
    assert!(s.sim().bodies.pieces.iter().all(|p| p.asleep.is_some()), "none in flight, so it saves");
    let bytes = s.save_bytes().unwrap();
    let mut t = fv_wasm::sandbox::Sandbox::load_bytes_local(&bytes).unwrap();
    for k in 0..100 {
        s.step(1);
        t.step(1);
        assert_eq!(s.sim().world.lying, t.sim().world.lying, "tick {k} after the load: the map");
        assert_eq!(s.sim().hash(), t.sim().hash(), "tick {k} after the load: the world");
    }
}

/// The map in odd poses: over generated soak scenes, every cell on the map
/// lies within a cell of its piece's own (its cells' centres, `Asleep.map`),
/// holds at most all of a cell, and a map built afresh is the one kept.
/// (The soak's own checks, books and `first_impossible` each tick, run too.)
#[test]
fn the_map_of_lying_pieces_keeps_to_its_pieces_in_any_pose() {
    let (mut seen, known) = (0, fv_soak::known());
    for seed in 0..24 {
        let sc = fv_soak::generate(seed, fv_soak::Profile::SHORT);
        // (A failure a known row matches is one of the soak's filed bugs.)
        if let Err(f) = fv_soak::run(&sc, &fv_soak::Opts { timed: false, ..fv_soak::Opts::default() }) { if fv_soak::known_match(&f, &known).is_none() { panic!("seed {seed}: {f:#?}") } }
        fv_soak::watch(&sc, |s, tick| {
            let sim = s.sim();
            let w = &sim.world;
            for (g, l) in &w.lying {
                seen += 1;
                assert!(l.share > 0 && l.share <= 1024, "seed {seed} tick {tick}: share {} at {g:?}", l.share);
                let p = sim.bodies.pieces.iter().find(|p| p.id == l.piece).unwrap_or_else(|| panic!("seed {seed} tick {tick}: piece {} on the map at {g:?} is gone", l.piece));
                let map = &p.asleep.as_ref().unwrap_or_else(|| panic!("seed {seed} tick {tick}: piece {} on the map is awake", l.piece)).map;
                assert!(map.iter().any(|m| (0..3).all(|a| m[a].abs_diff(g[a]) <= 1)), "seed {seed} tick {tick}: {g:?} is more than a cell from piece {}'s cells", l.piece);
            }
            if tick % 20 == 0 {
                let mut fresh = w.clone();
                fresh.lying_key = Default::default();
                sim.bodies.rebuild_lying(&mut fresh);
                assert_eq!(fresh.lying, w.lying, "seed {seed} tick {tick}: the map built afresh");
            }
        });
    }
    assert!(seen > 0, "no piece lay asleep in 24 scenes");
}

/// Bug 110 (host p7 seed 6355267): a person stands on the 10 cm of soil over a
/// hollow. It gives way, fills the hollow in one tick, and the air that was in it
/// goes into the pores of one soil cell beside: 12 g in 450 ml, 21 times too much.
#[test]
fn a_roof_that_caves_in_packs_its_air_into_no_one_cell() {
    play("scene ground 8 24 8 1\nput lo0 hi29 -2 4x4x1 air 5\nbody lo1 hi21\nstep 40\n");
}

/// The light a twilight sky of `w` W/m² sends to a meadow's top cells and to an
/// upright stone post in it (per cell), for each W/m² of sky (three colours together).
fn twilight_on_meadow(w: f64) -> (f64, f64) {
    use fv_core::twilight;
    let mut s = fv_wasm::sandbox::Sandbox::new("ground", 24, 24, 24, 1).unwrap();
    let g = s.ground(12, 12);
    s.put_box(12, 12, g + 1, 12, 12, g + 8, "solid", fv_core::substance::STONE, false, 0, 15.0).unwrap();
    s.sim_mut().sky = twilight::sky(w * twilight::SKY_LM_PER_W, [0, 0, -65_536], true);
    // (The sky's light comes a part a tick: eight rounds to settle, sixteen summed.)
    s.step(64);
    let (mut meadow, mut post) = (0i64, 0i64);
    for _ in 0..128 {
        s.step(1);
        let sim = s.sim();
        let at = |x: usize, y: usize, z: i32| sim.light.incident[sim.world.idx(x, y, z as usize)].iter().sum::<i64>();
        for y in 2..8 { for x in 2..8 { meadow += at(x, y, g) } }
        for z in 4..8 { post += at(12, 12, g + z) }
    }
    let per = |uj: i64, cells: f64| uj as f64 / 128.0 / cells / w;
    (per(meadow, 36.0), per(post, 4.0))
}

/// Bug 76 (WO28's dusk clips): the last light of the day is lost in the grass. For
/// each watt of sky a meadow should catch as much of a faint one as of a bright
/// one. At 0.05 W/m² it gets 29 % less than at 0.5, at 0.01 it gets 92 % less; bare
/// stone gets the same at all three.
#[test]
fn a_meadow_catches_its_share_of_a_faint_sky() {
    let (bright, faint) = (twilight_on_meadow(0.5).0, twilight_on_meadow(0.05).0);
    assert!(faint > 0.9 * bright, "a meadow under a sky of 0.05 W/m² gets {:.0} % of the light, watt for watt, that it gets under 0.5", 100.0 * faint / bright);
}

/// Bug 77 (WO28's dusk clips): below 1 W/m² the sky's light comes only from straight
/// overhead, so upright things go dark at dusk. Under an even sky each side of a
/// post gets half of what level ground does, so its four sides twice as much
/// together. Under 2 W/m² they get 1.4 times as much (the box takes in no sky by its
/// sides), under 0.9 a hundredth.
#[test]
fn a_twilight_sky_lights_upright_stone() {
    let share = |w| { let (meadow, post) = twilight_on_meadow(w); post / meadow };
    let (day, dusk) = (share(2.0), share(0.9));
    assert!(day > 0.7, "under 2 W/m² of sky a post gets {day:.2} of what the meadow gets");
    assert!(dusk > 0.5 * day, "under 0.9 W/m² of sky a post gets {dusk:.3} of what the meadow gets, under 2 W/m² {day:.2}");
}

/// Bug 94 once more (host p8 seed 6338565): grass put down at 90 °C counts as alight
/// from the second tick on, though it's at 76 °C and cooling. So the block of mortar asleep on it is
/// to be squared up into the grid, and finds no room. Beside grass at 60 °C, or lit by a real flame
/// (60 tries), it lies there in peace.
#[test]
fn mortar_on_warm_grass_is_left_to_lie() {
    play("scene ground 8 8 8 1\nneed bodies.asleep > 0\nput hi3 hi0 -2 3x3x2 solid:3 90\nput hi1 lo30 3 1x1x1 solid:7 99\nstep 60\n");
}

/// Bug 110 again (host p9 seed 6406201): here a cell of the hollow stays empty as the
/// rest fills, and the air goes there: 11 g in a cell of open air, nine times too much.
#[test]
fn a_roof_that_caves_in_packs_its_air_into_no_empty_corner() {
    play("scene campfire 32 16 641099\nneed bodies.pieces > 0\nbody hi17 lo1\nbody lo1 lo40\nheat lo1 hi4 0 400 5\nput lo0 lo24 -1 2x4x1 solid:6 15\ngrow 365\nstep 7\nput lo0 hi3 -2 4x4x1 air 90\nheat hi0 lo1 1 500 60\n");
}

/// Bug 94 (host p9 seed 6406306): grass warmed for a second and a half, never past 152 °C,
/// goes on counting as alight as it cools. The brick that falls asleep on it at tick 45, with
/// the grass at 90 °C, is to be squared up into the grid, and finds no room. (The same with a
/// cold brick.)
#[test]
fn a_brick_on_warmed_grass_is_left_to_lie() {
    play("scene valley 12 428761\nneed bodies.asleep > 0\nheat hi0 hi1 1 500 30\nput hi0 hi1 2 1x1x1 solid:6 99\nstep 60\n");
}

/// Bug 63 from its other side (host aggrnull seed 7801774): stones laid on a step in a
/// meadow cut a 2x2x2 block in two, the grass on the step and the grass under the
/// stones' edge. In a 7 m/s wind the first part is drained, to 18 % of its air after
/// 40 ticks, and the second filled with it, to 7 times normal and still rising.
#[test]
fn a_niche_under_stones_is_not_pumped_full_by_the_wind() {
    play("scene valley 8 158723\nput lo3 lo9 0 2x3x1 solid:1 15\nwind -4924 -5122\nstep 60\n");
}

/// Bug 94 (host p5 seed 7204100): a flame touches grass for one tick, and at 55 °C it counts
/// as alight. The slab of soil asleep in it (four cells) is to be squared up into the
/// grid, and finds no room.
#[test]
fn soil_on_grass_a_flame_has_touched_is_left_to_lie() {
    play("scene ground 8 8 8 1\nneed bodies.asleep > 0\nput lo1 hi22 2 1x4x1 solid:2 99\nstep 4\ngrow 91\ngrow 91\nplant lo1 lo1 hazel\nstep 2\nput hi33 lo1 0 4x3x2 solid:1 90\nheat lo1 hi23 1 250 100\nheat lo1 lo0 0 500 1\nstep 60\n");
}

/// Bug 78 (WO28's dusk clips): bare soil in the far land is drawn 3 to 4 times darker
/// under the sky's light alone than the same soil near the player. The near one is right:
/// it gets 0.47 W/m² of light we see for each 1 of sky, of the 0.55 there is. The far
/// one's share (`far_light::SKY_OPEN`, 0.25) was fitted in a box that takes in no sky by
/// its sides.
#[test]
fn far_bare_soil_is_as_bright_as_near() {
    use fv_core::{rad::Sky, substance::SOIL};
    let mut s = fv_wasm::sandbox::Sandbox::generated(40, 7).unwrap_or_else(|_| panic!("no valley"));
    let (cx, cy) = (s.size()[0] as i32 / 2, s.size()[1] as i32 / 2);
    s.set_focus(cx, cy);
    // The ground round the middle kept in fine detail, and so lit by the simulation: air put
    // over each brick's grass, and a touch of heat under it.
    let hold: Vec<_> = (-3..=3).flat_map(|j| (-3..=3).map(move |i| ((cx / 8 + i) * 8 + 4, (cy / 8 + j) * 8 + 4))).map(|(x, y)| (x, y, s.ground(x, y))).collect();
    let mut bare = vec![];
    for y in cy - 6..cy + 6 { for x in cx - 6..cx + 6 {
        let z = s.ground(x, y);
        s.put_box(x, y, z, x, y, z, "solid", SOIL, false, 0, 10.0).unwrap_or_else(|_| panic!("soil"));
        s.put_box(x, y, z + 1, x, y, z + 4, "air", 0, false, 0, 10.0).unwrap_or_else(|_| panic!("air"));
        if (x - cx).abs() < 4 && (y - cy).abs() < 4 { bare.push([x as i64, y as i64, z as i64]) }
    }}
    s.sim_mut().sky = Sky { sky_w_m2: 20, clear: false, ..Sky::NIGHT };
    let (mut near, mut far, mut n) = (0.0, 0.0, 0);
    for t in 0..230 {
        if t % 10 == 0 { for &(x, y, z) in &hold {
            s.put_box(x, y, z + 1, x, y, z + 1, "air", 0, false, 0, 10.0).unwrap_or_else(|_| panic!("air"));
            s.heat(x, y, z - 1, 5);
        }}
        s.step(1);
        if t < 150 || t % 8 != 0 { continue }
        let view = s.valley_view().unwrap();
        for &[x, y, z] in &bare {
            let q = [x - view.at[0] as i64, y - view.at[1] as i64, z - view.at[2] as i64];
            // (Not in fine detail just then: not in the view.)
            if q.iter().zip([view.nx, view.ny, view.nz]).any(|(&v, n)| v < 0 || v >= n as i64) { continue }
            let q = q.map(|v| v as usize);
            let seen = view.cells[(q[2] * view.ny + q[1]) * view.nx + q[0]].light;
            let Some(quiet) = s.valley_state().unwrap().quiet_light(s.sim(), x, y, z) else { continue };
            if seen == quiet { continue } // (Not in a light window just then.)
            (near, far, n) = (near + seen.iter().sum::<f32>() as f64, far + quiet.iter().sum::<f32>() as f64, n + 1);
        }
    }
    assert!(n > 100, "bare soil lit by the simulation: only {n} readings");
    let (near, far) = (near / n as f64, far / n as f64);
    assert!((0.75..1.33).contains(&(far / near)), "under 20 W/m² of sky bare soil is lit by {far:.2} W/m² far off and by {near:.2} near: {:.2} times", far / near);
}

/// Bug 114 (host p8 seed 6305167): a twentieth of the warmth a person sheds goes into the
/// cell under their feet, once a second, however little is in it (`fv_body::GROUND_SHARE`).
/// Here that is a puddle that has dried to 1.5 mg by a hot block: 6 J make it liquid water
/// at 1 067 °C. Without the person it stays at 100 °C and dries up.
#[test]
fn warm_feet_do_not_overheat_a_film_of_water() {
    play("scene ground 8 8 8 1\nput hi0 lo1 -1 3x4x3 solid:8 900\nstep 6\nput lo39 lo1 1 1x1x1 water:1000 15\nstep 63\nheat hi1 hi0 1 500 5\nstep 82\nheat lo13 lo0 2 500 5\nstep 4\nbody lo24 lo0\nstep 15\n");
}

/// Two fires well apart: the second's windows touch and share one flow, held
/// by one of them that isn't the world's first window (the first fire's).
/// Every tick's save reads back as the world it came from. (WO31 bug 116:
/// each window's light is saved at the window's own size, and the import took
/// the holder's to be as large as the flow it holds: "a steady light part
/// ends early", so the save, or a friend's join, was refused. Soak seed
/// 6339948.)
#[test]
fn a_save_with_two_fires_apart_loads() {
    use fv_core::gen::{Edits, Generator, Params as GenParams};
    use fv_core::{checkpoint, levels::Params, rad::Sky, sim::{Command, Scheduled, Sim}, substance::GRASS, units::joules};
    const N: i32 = 24;
    let g = Generator::new(7, GenParams { lake_tile: 1_024, tile_margin: 256, ..GenParams::default() });
    // Grass beside the river, in the middle of the box, for the first fire;
    // the second near a corner.
    let f = (0..400i64).map(|d| { let (x, y) = (g.params().valley_x + 30 + d, 160); [x, y, g.height(x, y) + 1] }).find(|&[x, y, z]| {
        let l = ((z.rem_euclid(8) * 8 + y.rem_euclid(8)) * 8 + x.rem_euclid(8)) as usize;
        g.brick([x, y, z].map(|v| v.div_euclid(8) as i32)).cell(l).substance == GRASS
    }).expect("grass");
    let c = [(f[0] / 8) as i32 - N / 2, (f[1] / 8) as i32 - N / 2];
    let spans: Vec<(i32, i32)> = (c[1]..c[1] + N).flat_map(|by| (c[0]..c[0] + N).map(move |bx| (bx, by))).map(|(bx, by)| g.column_span(bx, by)).collect();
    let (lo, hi) = (spans.iter().map(|s| s.0).min().unwrap(), spans.iter().map(|s| s.1).max().unwrap());
    let w = g.pool(Edits::new(), [c[0], c[1], lo], [N as usize, N as usize, (hi - lo + 3) as usize], (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    let ground = |x: i64, y: i64| [x, y, g.height(c[0] as i64 * 8 + x, c[1] as i64 * 8 + y) + 1 - lo as i64 * 8];
    let (first, second) = (ground(f[0] - c[0] as i64 * 8, f[1] - c[1] as i64 * 8), ground(170, 20));
    let (mut seq, mut fine) = (0, Vec::new());
    for at in [first, second] { for dy in 0..4 { for dx in 0..4 {
        let [x, y, z] = [at[0] + dx, at[1] + dy, at[2]];
        for tick in 0..60 { seq += 1; sim.schedule(Scheduled { tick, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(400) } }); }
        let k = [x, y, z].map(|v| (v / 8) as i32);
        if at == first && !fine.contains(&k) { fine.push(k) }
    }}}
    sim.enable_levels_gen(Params { split: 99, ..Params::default() }, &fine);
    let (mut tried, mut refused) = (0, Vec::new());
    for _ in 0..24 {
        sim.step();
        // (The first window's own flow, and another window holding one that
        // more than one share.)
        let e = sim.flow.edge.as_ref().unwrap();
        if sim.bodies.in_flight() || !e.others.iter().any(|o| o.vel.is_empty()) { continue }
        tried += 1;
        match checkpoint::try_import(&checkpoint::export(&sim)) {
            Ok(b) => assert_eq!(b.hash(), sim.hash(), "tick {}: another world read back", sim.world.tick),
            Err(why) => refused.push(format!("tick {}: {why}", sim.world.tick)),
        }
    }
    assert!(tried > 0, "no windows ever shared a flow");
    assert!(refused.is_empty(), "{} of {tried} saves don't load: {}", refused.len(), refused.join("; "));
}

/// A generated valley (`n` bricks a side, its corner `at` from the river
/// bricks) with flames held to its ground: each `(x, y, from, ticks, wide)`,
/// `wide` cells square, 400 J a cell a tick. The first fire's bricks start
/// fine, if `fine`.
fn valley_with_fires(n: i32, at: [i32; 2], split: u32, wind: [i64; 2], fine: bool, fires: &[(i64, i64, u64, u64, i64)]) -> fv_core::sim::Sim {
    use fv_core::gen::{Edits, Generator, Params as GenParams};
    use fv_core::{levels::Params, rad::Sky, sim::{Command, Scheduled, Sim}, units::joules};
    let g = Generator::new(7, GenParams { lake_tile: 1_024, tile_margin: 256, ..GenParams::default() });
    let c = [(g.params().valley_x / 8) as i32 + at[0], at[1]];
    let spans: Vec<(i32, i32)> = (c[1]..c[1] + n).flat_map(|by| (c[0]..c[0] + n).map(move |bx| (bx, by))).map(|(bx, by)| g.column_span(bx, by)).collect();
    let (lo, hi) = (spans.iter().map(|s| s.0).min().unwrap(), spans.iter().map(|s| s.1).max().unwrap());
    let w = g.pool(Edits::new(), [c[0], c[1], lo], [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    let (mut seq, mut keys) = (0, Vec::new());
    for (i, &(x0, y0, from, ticks, wide)) in fires.iter().enumerate() {
        let z = g.height(c[0] as i64 * 8 + x0, c[1] as i64 * 8 + y0) + 1 - lo as i64 * 8;
        for y in y0..y0 + wide { for x in x0..x0 + wide {
            for tick in from..from + ticks { seq += 1; sim.schedule(Scheduled { tick, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: joules(400) } }); }
            let k = [x, y, z].map(|v| (v / 8) as i32);
            if i == 0 && fine && !keys.contains(&k) { keys.push(k) }
        }}
    }
    sim.flow.wind_mean = wind;
    sim.flow.wind_now = Some(wind);
    sim.enable_levels_gen(Params { split, ..Params::default() }, &keys);
    sim
}

/// Plays `sim` to tick `to`; after each tick from `from` on it is saved and
/// loaded, and the loaded world must play the next tick as `sim` does.
fn loaded_worlds_play_on(mut sim: fv_core::sim::Sim, from: u64, to: u64) {
    use fv_core::{checkpoint, sim::Sim};
    let (mut beside, mut bad, mut tried): (Option<Sim>, Vec<String>, u32) = (None, Vec::new(), 0);
    while sim.world.tick < to {
        sim.step();
        if let Some(mut b) = beside.take() {
            b.step();
            if b.hash() != sim.hash() { bad.push(format!("tick {}: the world loaded a tick before is another ({} level bricks, {} in the one it was saved from)", sim.world.tick, b.levels.as_ref().unwrap().slots.len(), sim.levels.as_ref().unwrap().slots.len())) }
        }
        if sim.world.tick < from || sim.bodies.in_flight() { continue }
        tried += 1;
        match checkpoint::try_import(&checkpoint::export(&sim)) {
            Ok(b) if b.hash() == sim.hash() => beside = Some(b),
            Ok(_) => bad.push(format!("tick {}: loads as another world", sim.world.tick)),
            Err(e) => bad.push(format!("tick {}: {e}", sim.world.tick)),
        }
    }
    assert!(tried > 0, "nothing was saved");
    assert!(bad.is_empty(), "{} of {tried} loaded worlds don't play on as the one they were saved from: {}", bad.len(), bad.join("; "));
}

/// Bug 117 (WO31's touching-windows run, seed 20103): the level bricks a world
/// covers round its windows were worked out again only when its fine bricks
/// changed, but the windows are split by where the fire is, which moves
/// without that. The running world kept its old list, a loaded one worked
/// out a new one and covered other bricks at the next coarse step, so a
/// friend who joined then was out of step.
#[test]
fn a_world_loaded_as_a_fire_spreads_covers_the_same_ground() {
    loaded_worlds_play_on(valley_with_fires(16, [35, 52], 99, [500, 120], true, &[(20, 54, 0, 24, 4), (61, 14, 2, 28, 2)]), 23, 32);
}

/// Bug 119 (the same run, seed 94013): at a coarse step's end quiet level
/// bricks are let go. The windows kept the wind over them from the step's
/// start and carried by it through their sides at the next step's; a save
/// doesn't have it, so a loaded world carried nothing there.
#[test]
fn a_world_loaded_as_quiet_ground_is_let_go_has_the_same_wind() {
    use fv_core::{sim::{Command, Fill, Scheduled}, substance::WOOD, units::celsius};
    let mut sim = valley_with_fires(24, [35, 54], 50, [-3975, -4355], true, &[(65, 64, 0, 22, 2), (112, 13, 6, 22, 1), (154, 185, 13, 15, 4), (165, 64, 2, 15, 4)]);
    // Two pieces of wood set down in the grass.
    for (i, (tick, [x, y, z])) in [(8, [109, 143, 32]), (14, [5, 58, 28])].into_iter().enumerate() {
        sim.schedule(Scheduled { tick, peer: 0, seq: (1 << 24) + i as u32, command: Command::Put { x, y, z, fill: Fill::Solid { substance: WOOD, moisture: 120, bonds: 0 }, t: celsius(15) } });
    }
    loaded_worlds_play_on(sim, 24, 32);
}

/// Bug 118 (the same run, seed 71012 on host p7): a flame held to the river's
/// bed while the ground there is coarse. Its heat went into the coarse
/// cell's air, which it hasn't any of; once fine, 64 cells full of water
/// each held 500 J in a gas store without gas, for good, and the save was
/// refused ("a cell's temperature out of bounds").
#[test]
fn a_flame_held_under_water_warms_no_air_that_is_not_there() {
    use fv_core::checkpoint;
    let mut sim = valley_with_fires(8, [-18, 27], 50, [500, 120], false, &[(0, 32, 1, 5, 4)]);
    for _ in 0..12 {
        sim.step();
        let held: i64 = sim.world.cells.iter().filter(|c| c.gas.iter().all(|g| g.0 == 0)).map(|c| c.energy.0).sum();
        assert!(held < 1_000_000, "tick {}: cells without any gas hold {} J as if in gas; the save: {:?}", sim.world.tick, held / 1_000_000, checkpoint::try_import(&checkpoint::export(&sim)).err());
        assert_eq!((sim.energy_gap(), checkpoint::try_import(&checkpoint::export(&sim)).err()), (0, None), "tick {}", sim.world.tick);
    }
}

/// Bug 120 (WO19, 30 Dec): under a steady fire the level bricks never stop
/// growing. The mind lab's hearth (5.3 kW steady) in the page's 256 m
/// valley, as heat alone into 2 × 2 air cells over a stone bed (no wood
/// burns, no smoke): the air it displaces stays off the background by more
/// than the levels' tolerance, and each such brick covers its neighbours,
/// so the count climbs every tick, faster as it goes (2,926 at tick 50,
/// 3,724 at 250, 12,037 at 600, 87,678 at 1,200). The bound below is a
/// placeholder until the engine worker gives the real one: provisional.
/// The scene with its counts by tick: store wip/wo19/bug120/.
#[test]
fn a_steady_hearth_s_level_bricks_stop_growing() {
    let mut s = fv_wasm::sandbox::Sandbox::generated(256, 7).unwrap_or_else(|_| panic!("no valley"));
    let size = s.size();
    let (x, y) = (size[0] as i32 / 2 + 30, size[1] as i32 / 2);
    let z = s.ground(x, y) + 1;
    // A stone ring 1.4 m across round a 60 cm stone bed.
    for (x0, y0, x1, y1) in [(x - 7, y - 7, x + 6, y - 6), (x - 7, y + 5, x + 6, y + 6), (x - 7, y - 5, x - 6, y + 4), (x + 5, y - 5, x + 6, y + 4)] { s.put_box(x0, y0, z, x1, y1, z + 2, "solid", 1, true, 0, 15.0).unwrap_or_else(|_| panic!("ring")); }
    s.put_box(x - 3, y - 3, z, x + 2, y + 2, z, "solid", 1, true, 0, 15.0).unwrap_or_else(|_| panic!("bed"));
    let level = |s: &fv_wasm::sandbox::Sandbox| s.sim().levels.as_deref().map_or(0, |l| l.box_bricks());
    let mut at = Vec::new();
    for t in 1..=250 {
        // 5.3 kW: 265 J a tick of 50 ms.
        for d in 0..4 { assert!(s.heat(x + d % 2, y + d / 2, z + 1, 66), "the hearth's heat lands"); }
        s.step(1);
        if t == 150 || t == 250 { at.push(level(&s)) }
    }
    let (t1, t2) = (at[0], at[1]);
    // Provisional: the level bricks at tick 250 no more than 2 % above tick 150.
    assert!(t2 * 100 <= t1 * 102, "bug 120: under a steady 5.3 kW hearth the level bricks grew from {t1} at tick 150 to {t2} at tick 250");
}

/// Bug 121 (WO27, main 82535b09): eight small slabs and posts laid in a
/// valley, 137 ticks of calm, then a wind of (-495, -309) mm/s. 55 ticks on,
/// one open cell at ground level, [32, 1, 29], holds exactly twice its
/// background air (200.0 %): a whole cell of air put into one, as in bug 28,
/// but with nothing falling that we know of.
#[test]
fn a_wind_change_packs_no_cell_with_twice_its_air() {
    play("fv-soak 1\nscene valley 8 377889\n\
          put lo33 lo53 0 2x5x1 solid:2 15\nput lo13 lo45 0 2x2x1 solid:5 15\nput lo8 lo25 0 1x1x3 solid:2 15\n\
          step 5\nput lo10 lo58 0 1x1x8 solid:1 30\nstep 5\nput lo31 lo6 0 1x1x6 solid:1 30\nstep 1\n\
          put lo27 lo4 0 6x3x1 solid:6 30\nput lo21 lo35 0 4x6x1 solid:2 15\nput lo41 lo58 0 2x3x1 solid:1 30\n\
          step 6\nput lo3 lo9 0 1x1x7 solid:5 15\nstep 120\nwind -495 -309\nstep 72\n");
}

/// Bug 124 (push soak on a9051635, seed 31100006, shrunk): a block of iron
/// set down in a small box between two flames. 76 ticks in, a cell of solid
/// iron, with no room for gas, holds 386 in its gas store: heat with nothing
/// to hold it (`first_stranded`).
#[test]
fn iron_set_down_between_two_flames_strands_no_heat() {
    play("fv-soak 1\nneed burning > 0\nscene ground 8 8 16 1\nheat hi0 hi30 0 400 60\nput lo7 lo1 3 4x3x3 solid:8 90\nheat lo0 hi5 2 250 30\n");
}
