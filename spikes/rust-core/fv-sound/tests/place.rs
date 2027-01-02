//! A voice sounds of where it is: farther off or behind something it is duller as well
//! as quieter, the ground answers it, and what stands round the speaker rings on.

use fv_core::cell::Cell;
use fv_core::substance::*;
use fv_core::world::World;
use fv_sound::synth::Synth;
use fv_sound::hear::Around;
use fv_sound::voice::{Airway, Line};
use fv_sound::{hear_all, hear_in, mumble, Act, Cause, Event, Kind, Rooms, Way};
use fv_speech::{Intent, Manner, Meaning, Topic, Utterance};

const SR: u32 = 48_000;
const SAID: [i32; 3] = [40, 40, 20];

/// A box 20 m long with a floor of `floor` at 50 cm: a mouth is then 1.5 m up.
fn world(floor: u8) -> World {
    let mut w = World::new(200, 80, 80, 1, fv_core::units::celsius(15));
    fill(&mut w, [0, 0, 0], [199, 79, 4], floor);
    w
}
fn fill(w: &mut World, a: [usize; 3], b: [usize; 3], of: u8) {
    let c = Cell::solid_of(of, 1000, 0, fv_core::units::celsius(15), &w.subs);
    for z in a[2]..=b[2] { for y in a[1]..=b[1] { for x in a[0]..=b[0] { w.set(x, y, z, c) } } }
}
fn line() -> Line {
    let a = Airway::of_person(1_700_000, true);
    let u = Utterance::new(7, None, 40, Meaning::of(Intent::Tell, Topic::Nothing), Manner::plain(65));
    Line::says(Cause { who: 7, act: Act::Speaks, tick: 0 }, a, mumble::say(&u, &a))
}
fn event(l: &Line, t: u32) -> Event {
    let s = l.tick(t * 50_000);
    let mut e = Event::new(Kind::Voice, 0, SAID, s.bands().iter().sum(), 1);
    e.sung = Some(Box::new(s));
    e
}
/// How a voice gets from there to `at`.
fn way(w: &World, at: [i32; 3]) -> Way { hear_all(w, at, &[event(&line(), 5)], 8)[0].sung.as_ref().expect("a voice").1 }
/// What stands round it, as heard at `at`.
fn round(w: &World, at: [i32; 3]) -> Option<Around> { hear_all(w, at, &[event(&line(), 5)], 8)[0].around }
/// All of it as heard there, both ears, and a second after it.
fn play(w: &World, at: [i32; 3]) -> Vec<f32> {
    let (l, mut synth, mut out) = (line(), Synth::new(SR), Vec::new());
    for t in 0..l.long_us().div_ceil(50_000) + 20 { synth.tick(&hear_all(w, at, &[event(&l, t)], 8)); synth.render(&mut out, SR as usize / 20) }
    out
}
fn db(x: &[f32]) -> f64 { 10.0 * (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len().max(1) as f64 * 1e10).max(1e-9).log10() }

/// The same with a room 4 by 4 by 3 m round the speaker.
fn walled(of: u8) -> World {
    let mut w = world(SOIL);
    for (a, b) in [([20, 20, 5], [61, 21, 36]), ([20, 60, 5], [61, 61, 36]), ([20, 20, 5], [21, 61, 36]), ([60, 20, 5], [61, 61, 36]), ([20, 20, 35], [61, 61, 36])] { fill(&mut w, a, b, of) }
    w
}

#[test]
fn far_or_hidden_it_is_duller_as_well_as_quieter() {
    let w = world(SOIL);
    let (near, far) = (way(&w, [50, 40, 20]), way(&w, [1_040, 40, 20]));
    eprintln!("1 m: {near:?}\n100 m: {far:?}");
    assert!(near.near > 50 * far.near);
    // At 8 kHz 100 m of air takes some 12 dB, at 4 kHz 3, and nothing to speak of under 1 kHz.
    assert!(near.octaves.iter().all(|o| (985..=1_015).contains(o)), "{:?}", near.octaves);
    assert!((200..320).contains(&far.octaves[7]) && (650..760).contains(&far.octaves[6]) && (1_000..1_060).contains(&far.octaves[0]), "{:?}", far.octaves);
    // Behind a wall 20 cm thick: muffled.
    let mut walled = world(SOIL);
    fill(&mut walled, [60, 0, 5], [61, 79, 70], BRICK);
    let (open, hidden) = (way(&w, [80, 40, 20]), way(&walled, [80, 40, 20]));
    eprintln!("behind a wall: {hidden:?}");
    assert!(hidden.near < open.near / 4 && hidden.octaves[7] < 600 && hidden.octaves[1] > 1_400);
}

#[test]
fn the_ground_answers_by_how_far_round_it_is() {
    // A mouth 1.5 m up, ears as high, 3 m apart: by the ground it is √(3² + 3²) = 4.24 m,
    // 1.24 m more, 3.6 ms; and soft ground gives back less than stone.
    let at = [70, 40, 20];
    let (soil, stone) = (way(&world(SOIL), at).bounce.unwrap(), way(&world(STONE), at).bounce.unwrap());
    eprintln!("soil {soil:?}, stone {stone:?}");
    assert!((3_500..3_750).contains(&soil.after_us) && soil.after_us == stone.after_us);
    assert!((600..720).contains(&stone.left) && soil.left < stone.left * 3 / 4 && soil.highs < stone.highs / 2);
    // Nothing under them, nothing back.
    assert_eq!(way(&World::new(200, 80, 80, 1, fv_core::units::celsius(15)), at).bounce, None);
}

#[test]
fn a_room_rings_and_a_meadow_does_not_and_close_is_clear() {
    let (open, room) = (world(SOIL), walled(BRICK));
    assert_eq!(round(&open, [50, 40, 20]), None);
    let (by, across) = (round(&room, [45, 40, 20]).unwrap(), round(&room, [57, 40, 20]).unwrap());
    eprintln!("half a metre off {by:?}, across the room {across:?}");
    assert!(by.left * 2 < across.left && by.kept == across.kept && by.kept[1] > 700);
    // Heard: a tenth of a second after the last word, the room still sounds.
    let (a, b) = (play(&open, [57, 40, 20]), play(&room, [57, 40, 20]));
    let end = (line().long_us() as usize * SR as usize / 1_000_000 + 4_800) * 2;
    let tail = |x: &[f32]| db(&x[end..end + 9_600]);
    eprintln!("just after: {:.0} dB in the open, {:.0} in the room", tail(&a), tail(&b));
    assert!(tail(&b) > tail(&a) + 15.0 && tail(&b) < db(&b) - 5.0);
    // And it dies away: nothing of it is left a second later.
    assert!(db(&b[b.len() - 4_800..]) < tail(&b) - 15.0);
}

/// Everything rings in a room, each by what it is: a crack, a drip, a fire, a footstep on
/// the floor. In the open none does, and the wind that blows over the roof doesn't either.
#[test]
fn everything_rings_in_a_room_but_the_wind() {
    let (open, brick, wood) = (world(SOIL), walled(BRICK), walled(WOOD));
    let ear = [50, 40, 20];
    // (A step is on the floor, in the ground's own cell; a dropped log lies over it.)
    let floor = [32, 40, 4];
    for (kind, of, at, goes_on) in [(Kind::Break, STONE, [32, 40, 6], false), (Kind::Bubble, 0, [32, 40, 5], false), (Kind::Impact, WOOD, [32, 40, 6], false), (Kind::Tread, SOIL, floor, false), (Kind::FireRoar, WOOD, [32, 40, 6], true), (Kind::WindVeg, GRASS, [32, 40, 8], true)] {
        let e = Event::new(kind, of, at, 3_000_000_000, 7);
        let tail = |w: &World| {
            let (mut synth, mut out) = (Synth::new(SR), Vec::new());
            let on = if goes_on { 20 } else { 1 };
            for t in 0..on + 40 { synth.tick(&if t < on { hear_all(w, ear, &[e.clone()], 8) } else { Vec::new() }); synth.render(&mut out, SR as usize / 20) }
            // (What goes on fades over some ticks by itself.)
            let end = (on + if goes_on { 8 } else { 4 }) * SR as usize / 20 * 2;
            db(&out[end..end + 9_600])
        };
        let (a, b, c) = (tail(&open), tail(&brick), tail(&wood));
        eprintln!("{kind:?}: left a moment later {a:.0} dB in the open, {c:.0} in a room of wood, {b:.0} in one of brick");
        if kind == Kind::WindVeg { assert!((a - b).abs() < 0.1); continue }
        assert!(b > a + 10.0 && b > c + 3.0, "{kind:?} doesn't ring");
    }
}

/// The room stays where it is: who leaves it breathes and speaks in the open, and a room
/// that is pulled down rings no more.
#[test]
fn the_echo_stays_in_the_room() {
    let room = walled(BRICK);
    let l = line();
    let breath = |at: [i32; 3]| {
        let m = fv_sound::voice::Moment { flow: 900, throat: 4_000_000, rings: [500, 1_500, 2_500, 3_500], ..Default::default() };
        let mut e = Event::new(Kind::Voice, 0, at, 1_000_000, 1);
        e.sung = Some(Box::new(fv_sound::voice::Sung { who: 7, moments: [m; fv_sound::voice::LOOKS + 1], said: None }));
        e
    };
    // Someone speaks, in the room or outside it, and then both breathe outside.
    let play = |speaks: [i32; 3]| {
        let (mut synth, mut out, mut rooms) = (Synth::new(SR), Vec::new(), Rooms::default());
        for t in 0..140 {
            let ear = [188, 40, 20];
            let e = if t < 20 { let mut e = event(&l, t); e.at = speaks; e } else { breath([180, 40, 20]) };
            let heard = hear_in(&room, &mut rooms, if t < 20 { [speaks[0] + 8, 40, 20] } else { ear }, &[e], 8);
            assert_eq!(heard[0].around.is_some(), t < 20 && speaks == SAID, "tick {t}");
            synth.tick(&heard);
            synth.render(&mut out, SR as usize / 20);
        }
        out
    };
    let (inside, outside) = (play(SAID), play([180, 40, 20]));
    let end = inside.len() - 48_000;
    assert!((db(&inside[end..]) - db(&outside[end..])).abs() < 0.3, "{:.1} and {:.1} dB", db(&inside[end..]), db(&outside[end..]));

    // Remembered for two seconds, and then looked at again.
    let (mut w, mut rooms) = (world(SOIL), Rooms::default());
    let mut now = |w: &World| hear_in(w, &mut rooms, [50, 40, 20], &[event(&l, 5)], 8)[0].around;
    assert_eq!(now(&w), None);
    let tick = w.tick;
    w = walled(BRICK);
    w.tick = tick + 41;
    assert!(now(&w).is_some());
    w = world(SOIL);
    w.tick = tick + 82;
    assert_eq!(now(&w), None);
}

/// Of a crowd the eight loudest are heard to talk; the others cost nothing and change nothing.
#[test]
fn only_the_loudest_of_a_crowd_are_heard_to_talk() {
    let w = world(SOIL);
    let play = |n: u64| {
        let (mut synth, mut out) = (Synth::new(SR), Vec::new());
        for t in 0..20 {
            let all: Vec<Event> = (0..n).map(|k| { let mut e = event(&line(), t); e.at = [if k < 8 { 40 + k as i32 } else { 150 + k as i32 }, 40, 20]; e.sung.as_mut().unwrap().who = k + 1; e }).collect();
            synth.tick(&hear_all(&w, [50, 40, 20], &all, 24));
            synth.render(&mut out, SR as usize / 20);
        }
        out
    };
    let (eight, twelve, seven) = (play(8), play(12), play(7));
    assert!(eight == twelve && eight != seven);
}

/// The page plays the same: web/tests/sound-worklet-node.mjs holds its worklet to these
/// numbers (a steady sound of 60 dB in such a room, and what is left of it).
#[test]
fn the_page_rings_as_this_does() {
    let (mut synth, mut out) = (Synth::new(SR), Vec::new());
    let h = fv_sound::Heard { kind: Kind::Water, material: 0, material2: 0, towards: [0; 3], delay_us: 0, bands: [125_000; fv_sound::BANDS], seed: 1, diffuse: false, strike: None, how: Default::default(), cause: None, around: Some(Around { left: 1_000, between_us: 12_000, kept: [750, 800, 780] }), sung: None };
    for t in 0..40 { synth.tick(if t < 20 { std::slice::from_ref(&h) } else { &[] }); synth.render(&mut out, SR as usize / 20) }
    let at = |a: usize, b: usize| { let n = SR as usize / 20 * 2; db(&out[a * n..b * n]) };
    eprintln!("with the room {:.2} dB, a moment after {:.2}", at(10, 20), at(28, 32));
    assert!((at(10, 20) - 54.9).abs() < 1.0 && (at(28, 32) - 10.8).abs() < 2.0);
}

/// An echo has no note of its own: what comes back of a click is noise, and is like
/// itself at no time later. (Four delays in a ring, which it once was, scored over 0.5.)
/// It lasts as long as the walls let it, and the highs go first.
#[test]
fn an_echo_has_no_note_and_lasts_by_its_walls() {
    let back = |a: Option<Around>| {
        let (mut synth, mut out) = (Synth::new(SR), Vec::new());
        let h = fv_sound::Heard { kind: Kind::Break, material: STONE, material2: 0, towards: [0; 3], delay_us: 0, bands: [100_000; fv_sound::BANDS], seed: 9, diffuse: false, strike: None, how: Default::default(), cause: None, around: a, sung: None };
        for t in 0..50 { synth.tick(if t == 0 { std::slice::from_ref(&h) } else { &[] }); synth.render(&mut out, SR as usize / 20) }
        out.chunks(2).map(|c| c[0]).collect::<Vec<f32>>()
    };
    let dry = back(None);
    let fall = |x: &[f32], from: usize| { let e = |a: usize| x[a..a + 4_800].iter().map(|v| (*v as f64).powi(2)).sum::<f64>().max(1e-30).log10() * 10.0; (e(from) - e(from + 9_600)) * 5.0 };
    let mut falls = Vec::new();
    for (what, kept, seconds) in [("boards", [780, 890, 875], 0.75), ("brick", [955, 935, 905], 1.4)] {
        let wet = back(Some(Around { left: 1_000, between_us: 7_000, kept }));
        let x: Vec<f32> = wet.iter().zip(&dry).map(|(a, b)| a - b).collect();
        // (Each stretch brought to one level, so that the start doesn't count for all.)
        let at = 1_200..1_200 + 9_600;
        let y: Vec<f64> = at.map(|i| { let e: f64 = x[i - 240..i + 240].iter().map(|v| (*v as f64).powi(2)).sum(); x[i] as f64 / e.max(1e-20).sqrt() }).collect();
        let like = |lag: usize| y.iter().zip(&y[lag..]).map(|(a, b)| a * b).sum::<f64>();
        let note = (96..1_440).map(|l| like(l).abs() / like(0)).fold(0.0, f64::max);
        let db_s = fall(&x, 2_400);
        eprintln!("{what}: like itself {note:.2} at most, falls {db_s:.0} dB a second");
        assert!(note < 0.35, "{what} has a note");
        assert!((60.0 / db_s / seconds - 1.0).abs() < 0.35, "{what}: {:.2} s", 60.0 / db_s);
        falls.push(db_s);
    }
    assert!(falls[0] > 1.5 * falls[1]);
}

/// People swallow sound: a crowded room is quieter and dies away sooner than an empty one.
/// Whoever is beyond the wall makes no odds.
#[test]
fn a_crowded_room_echoes_less_than_an_empty_one() {
    let room = walled(BRICK);
    let with = |folk: Vec<[i32; 3]>| {
        let mut rooms = Rooms::default();
        rooms.folk = folk.into_iter().map(|p| (p, fv_sound::swallows(70))).collect();
        hear_in(&room, &mut rooms, [57, 40, 20], &[event(&line(), 5)], 8)[0].around.unwrap()
    };
    let crowd = (0..12).map(|k| [26 + 9 * (k % 4), 28 + 9 * (k / 4), 8]).collect();
    let (empty, full, outside) = (with(vec![]), with(crowd), with(vec![[100, 40, 8]; 12]));
    eprintln!("empty {empty:?}\ntwelve in it {full:?}");
    assert!(full.kept[1] + 30 < empty.kept[1] && full.left < empty.left + 1 && outside == empty);
    assert_eq!((fv_sound::swallows(0), fv_sound::swallows(70)), (0, 450));
}

/// A deep thud comes back as deep as it was: what the echo adds over 2 kHz is next to
/// nothing. (Each hop of the echo once ended with a click, heard as a rattle in the
/// footsteps on a wooden floor.)
#[test]
fn a_thuds_echo_has_no_rattle_in_it() {
    use fv_sound::strike::{Partial, Strike};
    let s = Strike { wait_us: 0, partials: vec![Partial { dhz: 800, rate: 25, pj: 1_000_000_000 }], click: fv_sound::strike::Pulse { us: 20_000, rise_us: 0, pj: 1 }, thump: Default::default(), crunch: Default::default(), later: Vec::new(), mass_g: 4_000, speed_mm_s: 500, contact_us: 20_000 };
    let h = fv_sound::Heard { kind: Kind::Tread, material: WOOD, material2: 0, towards: [0; 3], delay_us: 0, bands: [1_000; fv_sound::BANDS], seed: 9, diffuse: false, strike: Some(Box::new(s)), how: Default::default(), cause: None, around: None, sung: None };
    // (Its beginning has an edge of its own: what comes later is looked at.)
    let over = |crowd: bool| {
        let (mut synth, mut out) = (Synth::new(SR), Vec::new());
        let room = |t: usize| Around { left: 2_000, between_us: 7_800, kept: if crowd && t > 2 { [680, 790, 770] } else { [780, 890, 875] } };
        for t in 0..30 {
            // (Something that gives off nothing says how the room is now.)
            let faint = fv_sound::Heard { kind: Kind::Break, strike: None, bands: [0; fv_sound::BANDS], seed: t as u64, around: Some(room(t)), ..h.clone() };
            let first = fv_sound::Heard { around: Some(room(0)), ..h.clone() };
            synth.tick(&if t == 0 { vec![first] } else { vec![faint; 4] });
            synth.render(&mut out, SR as usize / 20);
        }
        let x: Vec<f64> = out.chunks(2).map(|c| c[0] as f64).skip(4_800).collect();
        // (Differences taken four times over: 80 Hz loses 160 dB by it, 10 kHz gains 2.)
        let mut y = x.clone();
        for _ in 0..4 { y = y.windows(2).map(|w| w[1] - w[0]).collect() }
        let level = |v: &[f64]| 10.0 * (v.iter().map(|v| v * v).sum::<f64>() / v.len() as f64).log10();
        level(&y) - level(&x)
    };
    let (still, fills) = (over(false), over(true));
    eprintln!("what is high in it: {still:.0} dB, and {fills:.0} while the room fills");
    assert!(still < -75.0 && fills < -75.0);
}
