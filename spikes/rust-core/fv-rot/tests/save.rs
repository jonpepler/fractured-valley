//! Saving and loading rot (`fv_rot::save`): a run loaded half way goes on to
//! the bit as the unbroken one.

use fv_core::cell::{Cell, MINERAL};
use fv_core::checkpoint;
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::substance::{CELL_VOLUME_ML, GRASS, LEAVES, SOIL, WOOD};
use fv_core::units::celsius;
use fv_core::world::World;
use fv_rot::kin::DAY_MS;
use fv_rot::{kin, save, subs, Params, Rot};

/// A body with fat on it, a loaf, a log and leaves on soil, all rotting.
fn scene() -> (Sim, Rot) {
    let t = celsius(17);
    let mut w = World::new(10, 9, 6, 7, t);
    let (flesh, food) = subs::add_to_world(&mut w);
    let fat = subs::fat_id(&w.subs).unwrap();
    let table = w.subs.clone();
    for y in 0..w.ny { for x in 0..w.nx { w.set(x, y, 0, Cell::solid_of(SOIL, 1000, 250, t, &table)) } }
    for x in 3..6 { for y in 3..5 { for z in 1..3 { w.set(x, y, z, Cell::solid_of(flesh, 1000, 2_300, t, &table)) } } }
    w.set(6, 3, 1, Cell::solid_of(fat, 1000, subs::FAT_WATER as _, t, &table));
    w.set(1, 1, 1, Cell::solid_of(food, 1000, 600, t, &table));
    w.set(8, 7, 1, Cell::solid_of(WOOD, 1000, 600, t, &table));
    w.set(1, 7, 1, Cell::solid_of(LEAVES, 1000, 1_500, t, &table));
    w.set(3, 7, 1, Cell::solid_of(GRASS, 1000, 900, t, &table));
    let sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.params.later_brood = 300; // Not the default, so it must be saved.
    rot.adopt_all(&sim);
    rot.adopt(&sim, [8, 7, 1]);
    rot.set_coat([3, 3, 2], [90, 60, 40]);
    rot.set_covered([[2, 1], [0, 3]]);
    // Someone's urine in the corner, with its urea.
    let mut c = *sim.world.get(9, 8, 0);
    c.solid[MINERAL].0 += 1_000_000 * CELL_VOLUME_ML / 1_000;
    c.set_temperature(t, &table);
    let mut w = sim.world.clone();
    w.set(9, 8, 0, c);
    let mut sim = Sim::new(w, Sky::NIGHT);
    assert!(rot.add_urea(&mut sim, [9, 8, 0], 1_000_000 * CELL_VOLUME_ML / 1_000).is_some());
    (sim, rot)
}

/// Saves both to bytes and loads them again, as the browser or a joining
/// player would.
fn through_bytes(mut sim: Sim, rot: Rot) -> (Sim, Rot) {
    save::put(&mut sim, &rot);
    let bytes = checkpoint::export(&sim);
    drop((sim, rot));
    let mut sim = checkpoint::import_with(&bytes, &subs::local());
    let rot = save::take(&mut sim).expect("reads").expect("was saved");
    assert!(sim.ext.is_empty(), "taken out");
    (sim, rot)
}

fn same(a: &(Sim, Rot), b: &(Sim, Rot), when: &str) {
    assert_eq!(a.0.world.hash(), b.0.world.hash(), "{when}: the world");
    assert_eq!((a.0.energy_gap(), a.0.mass_gap()), (0, 0), "{when}: books");
    assert_eq!((b.0.energy_gap(), b.0.mass_gap()), (0, 0), "{when}: books, loaded");
    assert_eq!(a.0.hash(), b.0.hash(), "{when}: the whole state");
    assert_eq!(save::encode(&a.1, &a.0), save::encode(&b.1, &b.0), "{when}: rot");
    assert_eq!(a.1.digest(), b.1.digest(), "{when}: rot's digest");
    b.1.check(&b.0).unwrap();
}

/// Skipping, in real weather, with days of it still to come at the save.
#[test]
fn rot_saved_half_way_through_a_skip_goes_on_as_if_unbroken() {
    let on = |(sim, rot): &mut (Sim, Rot), days: i64| rot.advance(sim, days * DAY_MS);
    let start = || { let mut s = scene(); s.1.weather_ahead((130..160).map(fv_weather::Lyneham::on)); s };
    let (mut whole, mut broken) = (start(), start());
    for part in [0, 3, 9, 13] {
        on(&mut whole, part);
        on(&mut broken, part);
        // (Within a day, too.)
        whole.1.advance(&mut whole.0, DAY_MS / 3);
        broken.1.advance(&mut broken.0, DAY_MS / 3);
        broken = through_bytes(broken.0, broken.1);
        same(&whole, &broken, &format!("after {part} more days"));
    }
    assert!(whole.1.eaten > 0 && whole.1.wetted > 0, "flies and rain were part of it");
    assert!(whole.1.volatilised > 0 && whole.1.patches[&[9, 8, 0]].alkali > 0, "and urine");
}

/// Played, and from played to skipped: what quiet patches are owed is kept.
#[test]
fn rot_saved_between_ticks_goes_on_as_if_unbroken() {
    let play = |(sim, rot): &mut (Sim, Rot), ticks: usize| for _ in 0..ticks { sim.step(); rot.after_tick(sim) };
    let start = || { let mut s = scene(); s.1.params.every = 20; s };
    let (mut whole, mut broken) = (start(), start());
    for ticks in [50, 331, 170] {
        play(&mut whole, ticks);
        play(&mut broken, ticks);
        broken = through_bytes(broken.0, broken.1);
        same(&whole, &broken, &format!("{ticks} ticks on"));
    }
    whole.1.advance(&mut whole.0, 2 * DAY_MS);
    broken.1.advance(&mut broken.0, 2 * DAY_MS);
    same(&whole, &broken, "skipped after");
}

#[test]
fn a_save_that_isnt_whole_is_refused_not_crashed_on() {
    let (mut sim, mut rot) = scene();
    rot.weather_ahead((0..5).map(fv_weather::Lyneham::on));
    rot.advance(&mut sim, DAY_MS);
    let good = save::encode(&rot, &sim);
    assert!(save::decode(&good, &sim).is_ok());
    for n in 0..good.len() { assert!(save::decode(&good[..n], &sim).is_err(), "cut at {n}") }
    let mut long = good.clone();
    long.push(0);
    assert!(save::decode(&long, &sim).is_err());
    let mut newer = good.clone();
    newer[3] = b'Z';
    assert!(save::decode(&newer, &sim).unwrap_err().contains("version"));
    // Any byte changed is refused, by its checksum; and one put right again
    // (by someone meaning harm) never crashes.
    let summed = |mut b: Vec<u8>| { let n = b.len() - 8; let h = b[..n].iter().fold(0xcbf2_9ce4_8422_2325u64, |h, x| (h ^ *x as u64).wrapping_mul(0x100_0000_01b3)); b[n..].copy_from_slice(&h.to_le_bytes()); b };
    assert_eq!(summed(good.clone()), good);
    for i in 0..good.len() {
        let mut b = good.clone();
        b[i] ^= 0xFF;
        assert!(save::decode(&b, &sim).is_err(), "byte {i}");
        let _ = save::decode(&summed(b), &sim);
    }
    // A patch's matter changed, its checksum right: it isn't this world's.
    let mut off = rot.clone();
    off.patches.values_mut().next().unwrap().pool[0] += 1;
    let mut b = save::encode(&off, &sim);
    assert_eq!(b[4], 0, "saved as not matching");
    b[4] = 1;
    assert!(save::decode(&summed(b), &sim).unwrap_err().contains("not this world's"));
    // Settings that would have more microbes die than there are.
    for (humus, breathed) in [(500, 501), (-1, 700), (100, -1), (i64::MAX, i64::MAX)] {
        let mut wrong = rot.clone();
        (wrong.params.death_to_som, wrong.params.death_breathed) = (humus, breathed);
        assert!(save::decode(&save::encode(&wrong, &sim), &sim).unwrap_err().contains("of the microbes that die"), "{humus} and {breathed}");
    }
    // A world without rot's substances.
    let plain = Sim::new(World::new(10, 9, 6, 7, celsius(17)), Sky::NIGHT);
    assert!(save::decode(&good, &plain).unwrap_err().contains("import_with"));
    // One saved without rot.
    assert!(save::take(&mut Sim::new(World::new(4, 4, 4, 1, celsius(17)), Sky::NIGHT)).unwrap().is_none());
}

/// The digest sees a change anywhere: each number in a patch, the totals,
/// the weather to come, the settings.
#[test]
fn the_digest_follows_every_part() {
    let (mut sim, mut rot) = scene();
    rot.weather_ahead((0..5).map(fv_weather::Lyneham::on));
    rot.advance(&mut sim, DAY_MS);
    let was = rot.digest();
    assert_eq!(rot.clone().digest(), was);
    let changes: [fn(&mut Rot); 11] = [
        |r| r.patches.values_mut().next().unwrap().pool[0] += 1,
        |r| r.patches.values_mut().last().unwrap().flags ^= 8,
        |r| r.patches.values_mut().last().unwrap().larvae ^= 1,
        |r| { r.patches.pop_first(); },
        |r| r.params.beetle_rate += 1,
        |r| r.eaten += 1,
        |r| r.steps += 1,
        |r| r.ends[7] += 1,
        |r| r.rain_ahead([0]),
        |r| r.set_coat([3, 3, 2], [90, 60, 41]),
        |r| r.set_covered([[1, 0]]),
    ];
    for (k, change) in changes.iter().enumerate() {
        let mut r = rot.clone();
        change(&mut r);
        assert_ne!(r.digest(), was, "change {k}");
    }
}

/// A refused save leaves nothing of itself in the world: it hashes, and saves
/// again, as if it had none.
#[test]
fn a_refused_save_is_gone_from_the_world() {
    let (mut sim, rot) = scene();
    let without = sim.hash();
    save::put(&mut sim, &rot);
    assert_ne!(sim.hash(), without);
    sim.ext.get_mut(&fv_core::ext_tags::MICROBES).unwrap()[40] ^= 1;
    assert!(save::take(&mut sim).is_err());
    assert!(!sim.ext.contains_key(&fv_core::ext_tags::MICROBES));
    assert_eq!(sim.hash(), without);
}

/// Saved just after someone dug into it, before rot has taken that in: still a
/// good save, and it goes on as the unbroken run does.
#[test]
fn a_save_made_just_after_an_edit_loads() {
    let play = |(sim, rot): &mut (Sim, Rot), ticks: usize| for _ in 0..ticks { sim.step(); rot.after_tick(sim) };
    let start = || { let mut s = scene(); s.1.params.every = 20; play(&mut s, 45); s };
    let dig = |(sim, _): &mut (Sim, Rot)| {
        // Half a body cell's matter moved to the one beside it.
        let (mut a, mut b) = (*sim.world.get(3, 3, 1), *sim.world.get(4, 3, 1));
        let m = a.solid[0].0 / 4;
        a.solid[0].0 -= m;
        b.solid[0].0 += m;
        sim.world.set(3, 3, 1, a);
        sim.world.set(4, 3, 1, b);
    };
    let (mut whole, mut broken) = (start(), start());
    dig(&mut whole);
    dig(&mut broken);
    assert!(broken.1.check(&broken.0).is_err(), "rot hasn't seen it yet");
    save::put(&mut broken.0, &broken.1);
    let bytes = checkpoint::export(&broken.0);
    let mut sim = checkpoint::import_with(&bytes, &subs::local());
    let rot = save::take(&mut sim).unwrap().unwrap();
    broken = (sim, rot);
    play(&mut whole, 100);
    play(&mut broken, 100);
    assert_eq!(whole.0.world.hash(), broken.0.world.hash());
    assert_eq!(whole.1.digest(), broken.1.digest());
}

/// A small body saved before its mixed-in fat was told apart ('E') has it told apart on
/// loading, and goes on as one that always had.
#[test]
fn a_small_bodys_fat_is_told_apart_in_an_older_save() {
    use fv_core::cell::VOLATILE;
    use fv_rot::{LIT_M, LIT_S};
    let t = celsius(17);
    let mut w = World::new(3, 3, 3, 1, t);
    let (flesh, _) = subs::add_local(&mut w.subs);
    let table = w.subs.clone();
    let mut c = Cell::solid_of(flesh, 20, 2_300, t, &table);
    let fat = c.solid[VOLATILE].0 / 2;
    c.solid[VOLATILE].0 += fat;
    c.set_temperature(t, &table);
    w.set(1, 1, 1, c);
    let sim = Sim::new(w, Sky::NIGHT);
    let mut rot = Rot::new();
    rot.adopt_all(&sim);
    let now = rot.patches[&[1, 1, 1]];
    assert!((now.pool[LIT_S] as i64 - fat).abs() * 100 <= fat);
    // As it was labelled then: all of it flesh.
    let p = rot.patches.get_mut(&[1, 1, 1]).unwrap();
    (p.pool[LIT_M], p.pool[LIT_S]) = (p.pool[LIT_M] + p.pool[LIT_S], 0);
    let got = save::decode(&save::encode_as(&rot, &sim, b'E'), &sim).unwrap();
    assert_eq!(got.patches[&[1, 1, 1]].pool, now.pool);
    got.check(&sim).unwrap();
}

/// Worlds saved before plant cover ('B'), before char that rots ('C'), before
/// bluebottles' maggots ('D'), before urea that takes hours ('E') and before the days to come
/// had sunlight ('F') open still, with what they lack worked out as for cells newly taken on, and with
/// the rates that changed since; rates someone set are left alone. They run on.
#[test]
fn saves_from_before_still_open() {
    let (mut sim, mut rot) = scene();
    rot.advance(&mut sim, 2 * DAY_MS); // Maggots at work.
    rot.params.k_lit_m = kin::per_year_milli(4_000);
    rot.params.k_lit_s = kin::per_year_milli(1_000);
    rot.params.larvae_rate = 125;
    let clock = |rot: &Rot| rot.patches[&[4, 3, 2]].larvae;
    assert_eq!(clock(&rot), 32, "17 °C for two days, as degree-days above 1 °C");
    for v in [b'B', b'C', b'D', b'E', b'F'] {
        let mut got = save::decode(&save::encode_as(&rot, &sim, v), &sim).unwrap();
        got.check(&sim).unwrap();
        assert_eq!(got.knows_cover(), v != b'B');
        assert_eq!(got.params.larvae_rate, if v >= b'E' { 125 } else { Params::default().larvae_rate });
        assert_eq!((got.params.k_lit_m, got.params.k_lit_s), (if v >= b'D' { rot.params.k_lit_m } else { Params::default().k_lit_m }, rot.params.k_lit_s));
        assert_eq!(got.patches.len(), rot.patches.len());
        for (at, p) in &got.patches {
            let q = rot.patches[at];
            assert_eq!((p.pool, p.n, p.nh4, p.no3), (q.pool, q.n, q.nh4, q.no3));
        }
        assert_eq!(clock(&got), if v >= b'E' { 32 } else { 72 }, "kept as a greenbottle's");
        assert!(v == b'F' || got.patches.values().all(|p| (p.urea, p.alkali) == (0, 0)), "urea broke down at once");
        assert!(got.patches.values().any(|p| p.rots_char > 0));
        got.set_covered([]);
        let mut sim = Sim::new(sim.world.clone(), Sky::NIGHT);
        got.advance(&mut sim, 30 * DAY_MS);
        got.check(&sim).unwrap();
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0));
    }
    let slot = |v: u8| { let mut s = Sim::new(sim.world.clone(), Sky::NIGHT); s.ext.insert(fv_core::ext_tags::MICROBES, save::encode_as(&rot, &sim, v)); save::is_from_before(&s) };
    assert_eq!([b'B', b'C', b'D', b'E', b'F', b'G'].map(slot), [true, true, true, true, true, false]);
    assert!(save::decode(&save::encode_as(&rot, &sim, b'A'), &sim).unwrap_err().contains("another version"));
}
