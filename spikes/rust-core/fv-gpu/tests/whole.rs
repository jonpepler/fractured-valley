//! The whole tick's physics in one submit (`fv_gpu::whole::GpuTick`:
//! diffusion, the flow, carrying, the reaction and radiation), put in the
//! sim in place of fv-core's five phases, gives the same world, flow and
//! light as the CPU every tick: with the state going up and coming back
//! each tick, and with it kept on the GPU between ticks (resident), where
//! commands, structure and a falling body change cells on the CPU mid-run.
//! Each tick traces one part of the steady sources and deposits all four;
//! every run here is long enough to replace each part at least twice, and
//! the steady cache (every part) is compared whenever the light is.
//!
//! `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo test --release -p fv-gpu --test whole`
#[path = "../../../../ci/gpu/need.rs"] mod need_gpu;
use fv_core::cell::{Cell, CHAR, VOLATILE};
use fv_core::rad::{Light, Sky};
use fv_core::scene::{bond_all, campfire, natural_bonds, valley};
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;
use fv_gpu::pool::{shuffled, Mode, PoolDiffusion};
use fv_gpu::whole::GpuTick;


fn same_light(t: u64, cpu: &Light, gpu: &Light) {
    let first = |a: &[[i64; 3]], b: &[[i64; 3]]| (0..a.len()).find(|&i| a[i] != b[i]);
    if let Some(i) = first(&cpu.incident, &gpu.incident) { panic!("tick {t}: incident light differs at cell {i}: cpu {:?} gpu {:?}", cpu.incident[i], gpu.incident[i]) }
    if let Some(i) = first(&cpu.glow, &gpu.glow) { panic!("tick {t}: glow differs at cell {i}: cpu {:?} gpu {:?}", cpu.glow[i], gpu.glow[i]) }
    if let Some(i) = (0..cpu.dose.len()).find(|&i| cpu.dose[i] != gpu.dose[i]) { panic!("tick {t}: dose differs at cell {i}: cpu {} gpu {}", cpu.dose[i], gpu.dose[i]) }
    assert_eq!(cpu.steady, gpu.steady, "tick {t}: the steady cache");
}

#[derive(Clone, Copy)]
struct Run { ticks: u64, resident: bool, sync_every: u64, rounds: Option<u32>, capacity: Option<[usize; 3]> }
const RUN: Run = Run { ticks: 40, resident: false, sync_every: 1, rounds: None, capacity: None };

/// Steps a CPU sim and a GPU one (`GpuTick` installed) side by side: the
/// flow, the edge tallies and the books every tick; the whole state (cells,
/// light, the sim's hash) every `sync_every` ticks, after `Sim::sync`.
/// Returns the GPU sim and its reruns. Every tick checks the pressure
/// solve's coarse correction on the GPU instead of waiting for the open
/// cells each tick: none is ever run again for it.
fn compare(make: impl Fn() -> Sim, r: Run) -> Option<(Sim, [u64; 2])> {
    let (mut a, mut b) = (make(), make());
    let n = b.world.bricks();
    let pool = need_gpu::need(PoolDiffusion::with_mode(&b.world, shuffled(n, 23), Mode::Scratch, true))?;
    let mut g = GpuTick::new(&b.world, pool);
    g.resident = r.resident;
    if let Some(k) = r.rounds { g.pool.tick_rounds = k }
    if let Some(c) = r.capacity { g.rad.capacity = c }
    let g = g.install(&mut b);
    for t in 0..r.ticks {
        a.step();
        b.step();
        assert!(a.flow == b.flow, "tick {t}: flow differs");
        assert_eq!(a.world.tallies, b.world.tallies, "tick {t}: tallies differ");
        assert_eq!(a.books, b.books, "tick {t}: books differ");
        if (t + 1) % r.sync_every == 0 || t + 1 == r.ticks {
            b.sync();
            if let Some(i) = (0..a.world.cells.len()).find(|&i| a.world.cells[i] != b.world.cells[i]) {
                panic!("tick {t}: cell {i} differs\n cpu {:?}\n gpu {:?}", a.world.cells[i], b.world.cells[i]);
            }
            same_light(t, &a.light, &b.light);
            assert_eq!(a.hash(), b.hash(), "tick {t}: sim hash differs");
            assert_eq!((b.energy_gap(), b.mass_gap()), (0, 0), "tick {t}: books");
            assert_eq!(b.first_impossible(), None, "tick {t}: a store went negative");
        }
    }
    let (reruns, agg) = { let g = g.lock().unwrap(); (g.reruns, g.pool.agg_events) };
    eprintln!("coarse correction: rebuilt after {} ticks, for the CPU's edits before {}, ticks run again {}", agg[0], agg[1], agg[2]);
    assert_eq!(agg[2], 0, "a tick ran with a coarse correction for other open cells");
    Some((b, reruns))
}

fn torch(sim: &mut Sim, cells: &[(usize, usize, usize)], ticks: u64, energy: Energy) {
    for t in 0..ticks { for (i, &(x, y, z)) in cells.iter().enumerate() { sim.schedule(Scheduled { tick: t, peer: 0, seq: i as u32, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy } }) } }
}

fn campfire_by_day() -> Sim {
    let f = campfire(24, 16);
    let mut sim = Sim::new(f.world, Sky::afternoon());
    torch(&mut sim, &f.torch, 30, joules(2_000));
    sim
}

fn campfire_at_night() -> Sim {
    let f = campfire(24, 16);
    let mut sim = Sim::new(f.world, Sky::NIGHT);
    torch(&mut sim, &f.torch, 30, joules(2_000));
    sim
}

/// The lit valley in a strong wind, by day (two carrying sub-steps, sunlight on its sides).
fn lit_valley_in_wind() -> Sim {
    let v = valley(7, 32, 32, 60);
    let (cx, cy) = (v.crib.0.min(28), v.crib.1.min(28));
    let gz = v.ground_at(cx, cy) as u16 + 1;
    let mut sim = Sim::new(v.world, Sky::afternoon());
    sim.flow.wind_mean = [1600, -700];
    for t in 0..40 { sim.schedule(Scheduled { tick: t, peer: 0, seq: 0, command: Command::Heat { x: cx as u16, y: cy as u16, z: gz, energy: joules(250) } }) }
    sim
}

#[test]
fn a_campfire_by_day_is_the_same_with_the_whole_tick_in_one_submit() {
    if let Some((sim, reruns)) = compare(campfire_by_day, Run { ticks: 50, ..RUN }) {
        assert!(sim.world.cells.iter().any(|c| c.lit), "nothing burnt");
        assert_eq!(reruns[0], 0, "every tick in one submit");
    }
}

#[test]
fn a_campfire_at_night_is_the_same_with_the_whole_tick_in_one_submit() {
    if let Some((sim, _)) = compare(campfire_at_night, Run { ticks: 40, ..RUN }) {
        assert!(sim.light.glow.iter().any(|g| g[0] > 0), "no flame light");
    }
}

/// Hot body fat over the fire, burning in the air beside it (`chem::beside`),
/// with the state kept on the GPU: nothing comes back for it between syncs.
#[test]
fn burning_fat_is_the_same_with_the_state_kept_on_the_gpu() {
    use fv_core::cell::{Cell, VOLATILE};
    let make = || {
        let f = campfire(24, 16);
        let mut w = f.world;
        fv_rot::subs::add_local(&mut w.subs);
        let id = fv_rot::subs::fat_id(&w.subs).unwrap();
        let mut c = Cell::solid_of(id, 1000, 150, celsius(15), &w.subs);
        for (i, (x, y)) in [(1, 1), (2, 1), (1, 2), (2, 2)].into_iter().enumerate() {
            c.set_temperature(celsius(350 + 150 * i as i64), &w.subs);
            w.set(f.fire.0 + x, f.fire.1 + y, 6, c);
        }
        let mut sim = Sim::new(w, Sky::afternoon());
        torch(&mut sim, &f.torch, 30, joules(2_000));
        sim
    };
    let fat = |s: &Sim| { let id = fv_rot::subs::fat_id(&s.world.subs).unwrap(); s.world.cells.iter().filter(|c| c.substance == id).map(|c| c.solid[VOLATILE].0).sum::<i64>() };
    let before = fat(&make());
    if let Some((sim, _)) = compare(make, Run { ticks: 40, resident: true, sync_every: 13, ..RUN }) {
        assert!(before - fat(&sim) > 100_000, "the fat didn't burn: {} µg", before - fat(&sim));
    }
}

/// Stone, wood and iron from 1 % to 100 % of a cell in the sun (bug 74):
/// what light they take and give, and how fast it reaches their core, change
/// where they turn opaque (5 %) and up to 20 %.
#[test]
fn slabs_of_every_thickness_in_the_sun_are_the_same_with_the_whole_tick_in_one_submit() {
    use fv_core::{cell::Cell, substance::*, units::*, world::World};
    compare(|| {
        let t = celsius(15);
        let mut w = World::new(16, 16, 16, 1, t);
        let subs = w.subs.clone();
        for y in 0..16 { for x in 0..16 { w.set(x, y, 0, Cell::solid_of(STONE, 1_000, 2, t, &subs)) } }
        for (i, share) in [10, 30, 49, 51, 80, 200, 500, 1_000].into_iter().enumerate() {
            for (k, sub) in [STONE, WOOD, IRON].into_iter().enumerate() { w.set(1 + 2 * i, 2 + 5 * k, 1, Cell::solid_of(sub, share, 0, t, &subs)) }
        }
        Sim::new(w, Sky::afternoon())
    }, Run { ticks: 40, ..RUN });
}

#[test]
fn a_lit_valley_in_wind_is_the_same_with_the_whole_tick_in_one_submit() { compare(lit_valley_in_wind, Run { ticks: 30, ..RUN }); }

/// The same valley fire with its grass marked living (`Cell::living`):
/// the mark goes up and comes back with the cells, through burning ones too.
#[test]
fn a_lit_valley_of_living_grass_is_the_same_with_the_state_kept_on_the_gpu() {
    let make = || {
        // Lit on open grass (`lit_valley_in_wind` lights the crib).
        let mut v = valley(7, 24, 24, 80);
        for c in v.world.cells.iter_mut() { if c.substance == GRASS { c.living = true } }
        let z = v.ground_at(12, 12) + 1;
        let mut s = Sim::new(v.world, Sky::afternoon());
        torch(&mut s, &[(12, 12, z as usize)], 60, joules(500));
        s
    };
    // Long enough that some of it is on fire at the end.
    let mut cpu = make();
    let ticks = (1..=120).find(|&t| { cpu.step(); t >= 24 && cpu.world.cells.iter().any(|c| c.living && c.lit) }).expect("living grass burns");
    let Some((b, _)) = compare(make, Run { ticks, resident: true, sync_every: 6, ..RUN }) else { return };
    assert!(b.world.cells.iter().any(|c| c.living && c.lit));
}

/// One round per fill: spreading flames overrun it, and those ticks run
/// again phase by phase, exactly.
#[test]
fn a_whole_tick_whose_flame_reach_overruns_is_run_again_exactly() {
    if let Some((_, reruns)) = compare(campfire_by_day, Run { ticks: 30, rounds: Some(1), ..RUN }) {
        if !need_gpu::optional() { assert!(reruns[0] > 0, "with one round a fill should overrun") }
    }
}

/// Too few packet slots: radiation runs again with more, exactly.
#[test]
fn a_whole_tick_with_too_few_packet_slots_is_the_same() {
    if let Some((_, reruns)) = compare(campfire_at_night, Run { ticks: 12, capacity: Some([8, 8, 2]), ..RUN }) {
        assert!(reruns[1] > 0, "the slots should have grown");
    }
}

// ── resident ───────────────────────────────────────────────────────────

#[test]
fn a_campfire_by_day_is_the_same_with_the_state_kept_on_the_gpu() {
    // The whole state compared every 7th tick: in between, the torch's
    // commands bring their bricks back and send them up again, and the
    // structure check (every 10th tick) brings every cell back.
    if let Some((sim, _)) = compare(campfire_by_day, Run { ticks: 50, resident: true, sync_every: 7, ..RUN }) {
        assert!(sim.world.cells.iter().any(|c| c.lit), "nothing burnt");
    }
}

#[test]
fn a_lit_valley_in_wind_is_the_same_with_the_state_kept_on_the_gpu() { compare(lit_valley_in_wind, Run { ticks: 30, resident: true, sync_every: 9, ..RUN }); }

#[test]
fn a_resident_tick_whose_flame_reach_overruns_is_run_again_exactly() {
    if let Some((_, reruns)) = compare(campfire_by_day, Run { ticks: 30, resident: true, sync_every: 6, rounds: Some(1), ..RUN }) {
        if !need_gpu::optional() { assert!(reruns[0] > 0, "with one round a fill should overrun") }
    }
}

#[test]
fn a_resident_tick_with_too_few_packet_slots_is_the_same() {
    if let Some((_, reruns)) = compare(campfire_at_night, Run { ticks: 12, resident: true, sync_every: 5, capacity: Some([8, 8, 2]), ..RUN }) {
        assert!(reruns[1] > 0, "the slots should have grown");
    }
}

// ── a falling body, with the state on the GPU ───────────────────────────

/// fv-core's falls test: a post (iron block on top) burnt through at its
/// foot by edits between ticks, on stone, at night.
fn post() -> Sim {
    let mut w = World::new(40, 40, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, celsius(18), &subs);
    let iron = Cell::solid_of(IRON, 1000, 0, celsius(18), &subs);
    for z in 0..4 { for y in 0..40 { for x in 0..40 { w.set(x, y, z, stone) } } }
    for z in 4..14 { for y in 19..21 { for x in 19..21 { w.set(x, y, z, wood) } } }
    for z in 14..17 { for y in 18..21 { for x in 19..22 { w.set(x, y, z, iron) } } }
    bond_all(&mut w, natural_bonds);
    let mut sim = Sim::new(w, Sky::NIGHT);
    // And a torch on the ground beside it, through the fall.
    torch(&mut sim, &[(24, 24, 4)], 2_000, joules(500));
    sim
}

/// The falls test's stand-in for a fire at the post's foot, for tick `tick`.
fn burn_foot(sim: &mut Sim, tick: u64) {
    if tick >= 200 { return }
    for z in 4..6 { for y in 19..21 { for (x, rate) in [(19usize, 120i64), (20, 60)] {
        let c = sim.world.get_mut(x, y, z);
        let gone = c.solid[VOLATILE].0 * rate / 1000;
        let char_gone = c.solid[CHAR].0 * rate / 2000;
        let solid = c.solid[0].0 + c.solid[1].0 + c.solid[2].0;
        let share = |e: i64| (e as i128 * (gone + char_gone) as i128 / solid.max(1) as i128) as i64;
        let heat = share(c.skin.0) + share(c.solid_energy.0);
        c.skin.0 -= share(c.skin.0);
        c.solid_energy.0 -= share(c.solid_energy.0);
        c.solid[VOLATILE].0 -= gone;
        c.solid[CHAR].0 -= char_gone;
        sim.books.commands -= heat as i128;
        sim.books.commands -= (gone * 15_600 + char_gone * 32_800) as i128;
        sim.books.commands_mass -= (gone + char_gone) as i128;
    }}}
}

/// The state stays on the GPU while the CPU edits cells between ticks,
/// commands heat the ground, the structure check runs, the post breaks off,
/// falls as a rigid body (its cells leave the grid and come back where it
/// lands) and the torch keeps burning: the same as the CPU throughout.
#[test]
fn a_falling_post_is_the_same_with_the_state_kept_on_the_gpu() {
    // Where the fall happens, found on the CPU alone.
    let mut probe = post();
    let (mut fell, mut landed) = (None, None);
    for t in 0..800u64 {
        burn_foot(&mut probe, t);
        probe.step();
        if fell.is_none() && probe.bodies.in_flight() { fell = Some(t) }
        if fell.is_some() && !probe.bodies.in_flight() { landed = Some(t); break }
    }
    let (fell, landed) = (fell.expect("the post fell"), landed.expect("and landed"));
    eprintln!("falls at tick {fell}, lands at tick {landed}");
    // Both on the CPU until a little before the fall, then one on the GPU.
    let start = fell.saturating_sub(12);
    let (mut a, mut b) = (post(), post());
    for t in 0..start { burn_foot(&mut a, t); a.step(); burn_foot(&mut b, t); b.step() }
    let n = b.world.bricks();
    let Some(pool) = need_gpu::need(PoolDiffusion::with_mode(&b.world, shuffled(n, 5), Mode::Scratch, true)) else { return };
    let mut g = GpuTick::new(&b.world, pool);
    g.resident = true;
    let g = g.install(&mut b);
    let mut flew = 0;
    for t in start..(landed + 6).min(start + 120) {
        burn_foot(&mut a, t);
        // Editing the world between ticks: bring it up to date first.
        if t < 200 { b.sync() }
        burn_foot(&mut b, t);
        a.step();
        b.step();
        if b.bodies.in_flight() { flew += 1 }
        assert!(a.flow == b.flow, "tick {t}: flow differs");
        assert_eq!(a.world.tallies, b.world.tallies, "tick {t}: tallies differ");
        assert_eq!(a.books, b.books, "tick {t}: books differ");
        if t % 5 == 0 || a.bodies.in_flight() != b.bodies.in_flight() {
            b.sync();
            if let Some(i) = (0..a.world.cells.len()).find(|&i| a.world.cells[i] != b.world.cells[i]) {
                panic!("tick {t}: cell {i} differs\n cpu {:?}\n gpu {:?}", a.world.cells[i], b.world.cells[i]);
            }
            same_light(t, &a.light, &b.light);
            assert_eq!(a.hash(), b.hash(), "tick {t}: sim hash differs");
            assert_eq!((b.energy_gap(), b.mass_gap()), (0, 0), "tick {t}: books");
        }
    }
    b.sync();
    assert_eq!(a.hash(), b.hash(), "the end: sim hash differs");
    assert!(flew > 0, "the post fell while the GPU kept the state");
    // The open cells changed (the post left the grid and came back) without
    // a tick waiting to read them: the CPU's edits were looked at, the GPU's
    // own changes flagged at each tick's end, and no tick ran again for it.
    let agg = g.lock().unwrap().pool.agg_events;
    eprintln!("coarse correction: rebuilt after {} ticks, for the CPU's edits before {}, ticks run again {}", agg[0], agg[1], agg[2]);
    assert!(agg[0] + agg[1] > 0, "the open cells changed");
    assert_eq!(agg[2], 0, "a tick ran with a coarse correction for other open cells");
}

// ── the steady sources' cache across a checkpoint ───────────────────────

/// A checkpoint taken mid-round of the steady sources' parts (part 3's turn
/// next: parts 0–2 traced this round, part 3 last round) and resumed with
/// the whole tick on the GPU, state resident: the GPU takes the cache's
/// four parts from the checkpoint and goes on exactly as the run that was
/// never stopped, every part replaced twice more.
#[test]
fn a_checkpoint_taken_mid_round_resumes_exactly_with_the_state_kept_on_the_gpu() {
    let mut a = campfire_by_day();
    for _ in 0..11 { a.step() }
    assert_eq!(a.world.tick % fv_core::rad::STEADY_EVERY, 3);
    let mut b = fv_core::checkpoint::import(&fv_core::checkpoint::export(&a));
    assert_eq!(a.hash(), b.hash(), "the checkpoint holds the whole state");
    let n = b.world.bricks();
    let Some(pool) = need_gpu::need(PoolDiffusion::with_mode(&b.world, shuffled(n, 23), Mode::Scratch, true)) else { return };
    let mut g = GpuTick::new(&b.world, pool);
    g.resident = true;
    let _g = g.install(&mut b);
    for t in 11..21 {
        a.step();
        b.step();
        assert_eq!(a.world.tallies, b.world.tallies, "tick {t}: tallies differ");
        assert_eq!(a.books, b.books, "tick {t}: books differ");
        if t % 3 == 0 || t == 20 {
            b.sync();
            same_light(t, &a.light, &b.light);
            assert_eq!(a.hash(), b.hash(), "tick {t}: sim hash differs");
            assert_eq!((b.energy_gap(), b.mass_gap()), (0, 0), "tick {t}: books");
        }
    }
}

/// A living lawn from afternoon to moonlight mid-run, state kept on the
/// GPU: its stomata close with the light, the same on both (the GPU's
/// substance table is rewritten when the daylight changes). A substance
/// added to the world after the GPU's table was built (as fv-rot adds
/// some) has no row there and must not be written past its end.
#[test]
fn a_lawn_whose_sky_goes_dark_is_the_same_with_the_state_kept_on_the_gpu() {
    let make = || {
        let mut w = World::new(16, 16, 16, 11, celsius(18));
        let subs = w.subs.clone();
        for y in 0..16 { for x in 0..16 {
            for z in 0..5 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 200, celsius(18), &subs)) }
            w.set(x, y, 5, Cell { living: true, ..Cell::solid_of(GRASS, 400, 1_200, celsius(18), &subs) });
        }}
        Sim::new(w, Sky::afternoon())
    };
    let (mut a, mut b) = (make(), make());
    let Some(pool) = need_gpu::need(PoolDiffusion::with_mode(&b.world, shuffled(b.world.bricks(), 23), Mode::Scratch, true)) else { return };
    let mut g = GpuTick::new(&b.world, pool);
    g.resident = true;
    let _g = g.install(&mut b);
    for s in [&mut a, &mut b] { let extra = s.world.subs[LEAVES as usize].clone(); s.world.subs.push(extra) }
    for t in 0..24 {
        if t == 8 { a.sky = Sky::NIGHT; b.sky = Sky::NIGHT }
        if t == 16 { a.sky = Sky::afternoon(); b.sky = Sky::afternoon() }
        a.step();
        b.step();
        assert!(a.flow == b.flow, "tick {t}: flow differs");
        if t % 4 == 3 {
            b.sync();
            assert_eq!(a.world.hash(), b.world.hash(), "tick {t}: world differs");
            same_light(t, &a.light, &b.light);
        }
    }
    assert_eq!((b.energy_gap(), b.mass_gap()), (0, 0));
}

/// Days skipped mid-run change every cell and the air outside
/// (`Sim::relax_to_weather`): the GPU goes on from them as the CPU does.
#[test]
fn the_ticks_after_a_skipped_winter_are_the_same_on_the_gpu() {
    let make = || Sim::new(campfire(24, 16).world, Sky::afternoon());
    let (mut a, mut b) = (make(), make());
    let n = b.world.bricks();
    let Some(pool) = need_gpu::need(PoolDiffusion::with_mode(&b.world, shuffled(n, 23), Mode::Scratch, true)) else { return };
    let mut g = GpuTick::new(&b.world, pool);
    g.resident = true;
    let _g = g.install(&mut b);
    for t in 0..36u64 {
        if t == 12 || t == 24 {
            let (air, humid) = if t == 12 { (celsius(2), 950) } else { (celsius(24), 500) };
            let v = fv_core::tables::tables().saturated_at(air) * humid / 1_000;
            for s in [&mut a, &mut b] { for _ in 0..3 { assert!(s.relax_to_weather(air, v, 86_400_000)) } }
        }
        a.step();
        b.step();
        assert_eq!(a.books, b.books, "tick {t}: books differ");
        if t % 6 == 5 {
            b.sync();
            assert!(a.world.cells == b.world.cells, "tick {t}: cells differ");
            assert_eq!(a.hash(), b.hash(), "tick {t}: hashes differ");
        }
    }
    assert_eq!((a.energy_gap(), a.mass_gap()), (0, 0));
}

/// A body drying with the state kept on the GPU: the same as on the CPU, and
/// no brick has to be read back for it (hides dry on the tick after the
/// structure check has read them all).
#[test]
fn a_body_dries_the_same_with_the_state_kept_on_the_gpu() {
    use fv_core::cell::Cell;
    let make = || {
        let mut w = campfire(24, 16).world;
        let (flesh, _) = fv_rot::subs::add_local(&mut w.subs);
        let subs = w.subs.clone();
        let z = (0..w.nz).rev().find(|&z| w.get(4, 4, z).has_solid()).unwrap() + 1;
        for x in 3..7 { for y in 3..5 { w.set(x, y, z, Cell::solid_of(flesh, 1000, 2_300, celsius(30), &subs)) } }
        Sim::new(w, Sky::afternoon())
    };
    let (mut a, mut b) = (make(), make());
    let n = b.world.bricks();
    let Some(pool) = need_gpu::need(PoolDiffusion::with_mode(&b.world, shuffled(n, 23), Mode::Scratch, true)) else { return };
    let mut g = GpuTick::new(&b.world, pool);
    g.resident = true;
    let g = g.install(&mut b);
    let water = |s: &Sim| s.world.cells.iter().filter(|c| s.world.subs[c.substance as usize].hide.present()).map(|c| c.water.0).sum::<i64>();
    let wet = water(&a);
    let mut read = 0;
    for t in 0..64u64 {
        if fv_core::hide::due(t) { read += g.lock().unwrap().stale_bricks() }
        a.step();
        b.step();
        assert_eq!(a.books, b.books, "tick {t}: books differ");
        if t % 9 == 8 {
            b.sync();
            assert!(a.world.cells == b.world.cells, "tick {t}: cells differ");
        }
    }
    b.sync();
    assert_eq!(a.hash(), b.hash());
    assert!(water(&a) < wet, "it dried");
    assert_eq!(read, 0, "nothing read back for it");
    assert_eq!((a.energy_gap(), a.mass_gap()), (0, 0));
}

// ── a sleeping piece, standing in the grid for radiation ────────────────

/// fv-core's leaning plank: six stone cells let go leaning against a post,
/// asleep there (stepped on the CPU till then), and heated to 700 °C so it
/// glows; by day. Radiation sees its cells in the grid's place (bug 88:
/// `World::radiate_as` on the GPU's whole tick).
fn sleeping_hot_plank() -> Sim {
    let mut w = World::new(24, 24, 24, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..24 { w.set(x, y, z, stone) } } }
    for z in 4..14 { w.set(14, 12, z, stone) }
    let plank: Vec<[usize; 3]> = (4..10).map(|z| [10usize, 12, z]).collect();
    for q in &plank { w.set(q[0], q[1], q[2], stone) }
    bond_all(&mut w, natural_bonds);
    w.get_mut(10, 12, 3).bonds &= !fv_core::cell::BOND_Z;
    let mut sim = Sim::new(w, Sky::afternoon());
    let mut tally = Default::default();
    sim.bodies.detach(&mut sim.world, &plank, &mut tally);
    sim.books.record(&tally);
    let h = sim.bodies.pieces[0].handle;
    let b = &mut sim.bodies.physics.bodies[h];
    let t = b.translation();
    b.set_position(fv_core::bodies::Pose::from_parts(t, fv_core::bodies::Rotation::from_axis_angle(fv_core::bodies::Vector::Y, 30f32.to_radians())), true);
    let mut tick = 0;
    while !(sim.bodies.pieces.iter().any(|p| p.asleep.is_some()) && !sim.bodies.in_flight()) {
        sim.step();
        tick += 1;
        assert!(tick < 1_000, "the plank fell asleep");
    }
    for (_, c) in sim.bodies.pieces[0].cells.iter_mut() {
        let heat = Cell::solid_of(STONE, 1000, 2, celsius(700), &subs);
        sim.books.commands += (heat.thermal().0 - c.thermal().0) as i128;
        (c.energy, c.solid_energy, c.skin) = (heat.energy, heat.solid_energy, heat.skin);
    }
    assert!(!sim.bodies.occupants(&sim.world).is_empty(), "the plank stands in the grid for radiation");
    sim
}

#[test]
fn a_sleeping_piece_is_the_same_with_the_whole_tick_in_one_submit() { compare(sleeping_hot_plank, Run { ticks: 24, ..RUN }); }

#[test]
fn a_sleeping_piece_is_the_same_with_the_state_kept_on_the_gpu() { compare(sleeping_hot_plank, Run { ticks: 24, resident: true, sync_every: 5, ..RUN }); }

/// Frost: grass at −5 °C on frozen soil under a clear night sky, in air
/// holding what saturates it at 0 °C, with frozen puddles on it; the whole
/// tick on the GPU, state kept there (radiation reads the ice's heat
/// capacity and where its heat is).
#[test]
fn frost_on_a_clear_night_is_the_same_with_the_state_kept_on_the_gpu() {
    let make = || {
        let t = celsius(-5);
        let mut w = World::new(16, 16, 8, 9, t);
        let subs = w.subs.clone();
        let sat0 = fv_core::tables::tables().saturated_at(celsius(0));
        let air = |c: &mut Cell| {
            let ml = c.gas_volume_ml(&subs);
            if ml <= 0 || c.gas_mass().0 == 0 { return }
            c.gas[Gas::Vapour as usize] = Mass(sat0 * ml / 1_000);
            c.set_temperature(t, &subs);
        };
        let mut grass = Cell::solid_of(GRASS, 1000, 0, t, &subs);
        air(&mut grass);
        for y in 0..16 { for x in 0..16 {
            for z in 0..4 { w.set(x, y, z, Cell::solid_of(SOIL, 1000, 150, t, &subs)) }
            if (x + y) % 5 == 0 {
                let mut p = Cell::puddle_um(300, t, &subs);
                p.ice = p.water;
                p.water = Mass(0);
                air(&mut p);
                w.set(x, y, 4, p);
            } else { w.set(x, y, 4, grass) }
        }}
        for c in w.cells.iter_mut() { if c.substance == NONE && !c.has_solid() { air(c) } }
        let mut outside = w.outside_air;
        air(&mut outside);
        w.outside_air = outside;
        let mut sim = Sim::new(w, Sky { clear: true, ..Sky::NIGHT });
        sim.flow.wind_mean = [0, 0];
        sim
    };
    if let Some((sim, _)) = compare(make, Run { ticks: 24, resident: true, sync_every: 1, ..RUN }) {
        assert!(sim.world.cells.iter().any(|c| c.substance == GRASS && c.ice.0 > 0), "frost formed on the grass");
    }
}
