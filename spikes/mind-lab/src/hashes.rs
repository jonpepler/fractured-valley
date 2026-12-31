//! The pinned determinism runs, shared by the tests and the `hashes` binary (which is also built
//! for wasm32 and run under node, so the native and browser builds can be compared).

use crate::fox::scenarios::{self, HomeMove, DAY, DAY2};
use crate::fox::sim::Pack;

/// (name, hash) for each pinned run. `pack_threads` steps the many-fox run on that many threads
/// (1 under wasm32, which has no threads here).
pub fn runs(pack_threads: usize) -> Vec<(&'static str, u64)> {
    let seed = scenarios::SEED;
    let mut v = vec![];
    let mut s = scenarios::meadow_fire(seed); s.run(DAY2 + 80); v.push(("two days, the dog, a night, a meadow fire", s.state_hash()));
    let mut s = scenarios::sleepless_days(seed, 2); s.run(2 * DAY); v.push(("sleepless, 2 quiet days", s.state_hash()));
    let mut s = scenarios::busy_day(seed); s.run(DAY + 50); v.push(("busy day", s.state_hash()));
    let mut s = scenarios::home_moved(seed, HomeMove::Daily, 4); s.run(4 * DAY); v.push(("den moved every night, 4 days", s.state_hash()));
    let mut s = scenarios::dog_charges(seed, 18); s.run(20); v.push(("the dog charges a quick fox", s.state_hash()));
    v.push(("16 foxes in one valley, 2 days", pack(seed, 16, 2 * DAY, pack_threads, &(0..16).collect::<Vec<_>>())));
    v
}

/// `n` foxes sharing one valley (berries, the dog, a fire, nights) for `ticks`, on `threads`
/// threads, stepping minds in `order`. Returns the hash of the world and every mind.
pub fn pack(seed: u64, n: usize, ticks: u32, threads: usize, order: &[usize]) -> u64 {
    let mut p = Pack::new(seed, n);
    p.w.script.push((120, crate::fox::world::Event::FireAt { x: 35, y: 16 }));
    p.w.script.push((170, crate::fox::world::Event::FiresOut));
    p.w.script.push((200, crate::fox::world::Event::DogChase));
    for d in 0..ticks / DAY + 1 { p.w.script.push((scenarios::night_of(d), crate::fox::world::Event::Night)); }
    for _ in 0..ticks { p.step(threads, order); }
    p.state_hash()
}

/// The pinned teaching runs (stage 2): people talking, a dry spring, an eavesdropper, a note lost
/// and a map, each stepped on `threads` threads in the order given (a permutation of 0..4).
pub fn people_runs(threads: usize) -> Vec<(&'static str, u64)> {
    use crate::people::person::Medium;
    use crate::people::scenarios::{Setup, Spring, BRYN, DAY, DEE};
    use crate::people::world::Event;
    let order: Vec<usize> = (0..4).collect();
    let drive = |mut v: crate::people::sim::Valley, ticks: u32| { for _ in 0..ticks { v.step(threads, &order); } v.state_hash() };
    let mut out = vec![];
    out.push(("teaching: told, found, thanked (1 day)", drive(Setup::new(1).temper(1).build(), DAY)));
    let mut s = Setup::new(2).temper(0); s.spring = Spring::DriesAt(5);
    out.push(("teaching: the spring dries, Ash corrects itself (3 days)", { let mut v = s.build(); let (x, y) = v.w.spring(); v.at(DAY + 20, Event::Put { who: 0, x: x + 2, y: y + 2 }); drive(v, 3 * DAY) }));
    let mut s = Setup::new(3).temper(2); s.pos[DEE] = (17, 25); s.knows[DEE].retain(|&x| x != crate::people::world::STREAM);
    out.push(("teaching: an eavesdropper (2 days)", drive(s.build(), 2 * DAY)));
    let mut s = Setup::new(4).temper(1); s.medium = Medium::Note; s.days = 5;
    out.push(("teaching: a note, lost on day 2 (5 days)", { let mut v = s.build(); v.at(2 * DAY + 50, Event::LoseNotes { who: BRYN }); drive(v, 5 * DAY) }));
    let mut s = Setup::new(5).temper(0); s.medium = Medium::Map;
    out.push(("teaching: a drawn map (1 day)", drive(s.build(), DAY)));
    out
}

/// The teaching valley (4 people, a note, a dry spring later) stepped on `threads` threads in
/// `order`, for `ticks`: the hash of the world and every mind.
pub fn people_order(threads: usize, order: &[usize], ticks: u32) -> u64 {
    use crate::people::scenarios::{Setup, Spring, DEE};
    let mut s = Setup::new(9).temper(1); s.medium = crate::people::person::Medium::Note; s.pos[DEE] = (17, 25); s.spring = Spring::DriesAt(400);
    let mut v = s.build();
    for _ in 0..ticks { v.step(threads, order); }
    v.state_hash()
}

/// The pinned danger runs (stage 3): a hunter and a forager meet a boar, alone or with allies, and
/// a call for help carries to two people out of sight. People and the boar step on `threads` threads.
pub fn danger_runs(threads: usize) -> Vec<(&'static str, u64)> {
    use crate::danger::runs::{build, build_cast, meet, Case, Cast, MEET, TEMPERS, WATCH};
    let drive = |mut v: crate::people::sim::Valley, seed: u64| { let order: Vec<usize> = (0..4).collect(); meet(&mut v, seed, 8); let _ = MEET; for _ in 0..WATCH { v.step(threads, &order); } v.state_hash() };
    let mut out = vec![];
    out.push(("danger: a hunter alone meets a boar", drive(build(&Case { seed: 1, temper: TEMPERS[1].1, allies: false, expected: true }, 700, 2).0, 1)));
    out.push(("danger: a forager with two allies is surprised", drive(build(&Case { seed: 2, temper: TEMPERS[3].1, allies: true, expected: false }, 700, 2).0, 2)));
    out.push(("danger: a cry for help to two out of sight", drive(build_cast(&Case { seed: 3, temper: TEMPERS[2].1, allies: true, expected: false }, &Cast { ally_dist: 16, calls: 700, ..Cast::default() }).0, 3)));
    out
}

/// A danger valley (Bryn, two allies, the boar) on `threads` threads with people stepped in `order`.
pub fn danger_order(threads: usize, order: &[usize]) -> u64 { danger_order_case(threads, order, false) }
/// The same, or (`call`) Bryn alone crying out to Cai and Dee out of sight.
pub fn danger_order_case(threads: usize, order: &[usize], call: bool) -> u64 {
    use crate::danger::runs::{build, build_cast, meet, Case, Cast, TEMPERS, WATCH};
    let mut v = if call { build_cast(&Case { seed: 6, temper: TEMPERS[2].1, allies: true, expected: false }, &Cast { ally_dist: 16, calls: 700, ..Cast::default() }).0 }
        else { build(&Case { seed: 5, temper: TEMPERS[0].1, allies: true, expected: true }, 700, 2).0 };
    meet(&mut v, 5, 8);
    for _ in 0..WATCH { v.step(threads, order); }
    v.state_hash()
}

/// The pinned hunt runs (stage 4): a planned hunt, the same people each hunting alone, and an
/// ambush of a person that one of the group gives away. Stepped on `threads` threads.
pub fn hunt_runs(threads: usize) -> Vec<(&'static str, u64)> {
    use crate::hunt::runs::{build, build_betrayal, BCase, Case, Lean, Mode, BETRAY_TICKS, HUNT_TICKS};
    let order: Vec<usize> = (0..4).collect();
    let drive = |mut v: crate::people::sim::Valley, ticks: u32| { for _ in 0..ticks { v.step(threads, &order); } v.state_hash() };
    vec![
        ("hunt: a planned hunt (seed 2)", drive(build(&Case { seed: 2, set: 1, mode: Mode::Planned }), HUNT_TICKS)),
        ("hunt: the same people, each alone (seed 2)", drive(build(&Case { seed: 2, set: 1, mode: Mode::Solo }), HUNT_TICKS)),
        ("hunt: an ambush given away (seed 1, Cai leans to Dee)", drive(build_betrayal(&BCase { seed: 1, set: 1, lean: Lean::Cai, caution: 10, honest_teller: false }), BETRAY_TICKS)),
        // (Review) A run where Ash overhears Bryn's whisper, so the wasm32 check covers it too.
        ("hunt: a careless teller overheard (seed 2, Bryn)", drive(build_betrayal(&BCase { seed: 2, set: 1, lean: Lean::Bryn, caution: 2, honest_teller: false }), BETRAY_TICKS)),
    ]
}

/// Round 2, stage 4: procedures and approach planning under the agreed rules: a planned hunt with
/// routes, the same people alone, alone thinking every 4 ticks (procedures between thinks), and the
/// betrayal with route planning.
pub fn stage4_runs(threads: usize) -> Vec<(&'static str, u64)> {
    use crate::hunt::runs::{BCase, Lean, BETRAY_TICKS, HUNT_TICKS};
    use crate::hunt::runs4::{drive4, drive_betrayal4, Arm, Case4};
    let order: Vec<usize> = (0..4).collect();
    let mut slow = Case4::new(3, 1, Arm::Alone, false); slow.every = 4;
    vec![
        ("stage 4: a planned hunt with approach planning (seed 2)", drive4(&Case4::new(2, 1, Arm::Planned, true), threads, &order, HUNT_TICKS)),
        ("stage 4: the same people, each alone (seed 2)", drive4(&Case4::new(2, 1, Arm::Alone, false), threads, &order, HUNT_TICKS)),
        ("stage 4: alone, thinking every 4 ticks (seed 3)", drive4(&slow, threads, &order, HUNT_TICKS)),
        ("stage 4: the betrayal with route planning (seed 1, Cai leans to Dee)", drive_betrayal4(&BCase::new(1, 1, Lean::Cai), threads, &order, BETRAY_TICKS)),
    ]
}

/// A hunt valley stepped on `threads` threads in `order`: a planned hunt (`betray` false) or the
/// betrayal (true). The hash of the world and every mind, the deer's included.
pub fn hunt_order(threads: usize, order: &[usize], betray: bool) -> u64 {
    use crate::hunt::runs::{build, build_betrayal, BCase, Case, Lean, Mode};
    let mut v = if betray { build_betrayal(&BCase { seed: 9, set: 2, lean: Lean::Bryn, caution: 10, honest_teller: false }) } else { build(&Case { seed: 7, set: 1, mode: Mode::Planned }) };
    for _ in 0..120 { v.step(threads, order); }
    v.state_hash()
}

/// The pinned village runs (stage 5): 30 people for two days in full detail and with the cheap
/// tier, and 50 people for a day with place pruning on. Every run on one thread (the village's
/// pool gives the same hash on any number: `tests/village_determinism.rs`).
pub fn village_runs() -> Vec<(&'static str, u64)> {
    use crate::village::runs::{run, Setup};
    let mut cheap = Setup::new(2, 30, 2); cheap.every = 4;
    let mut big = Setup::new(3, 50, 1); big.prune = true;
    // Round 2: every mind thinking every 4 ticks (the per-tick rates, buffered senses, reflexes).
    let mut slow = Setup::new(9, 20, 2); slow.think_every = 4;
    // Round 2, stage 3: a big brain every 4 ticks with a small brain between, and shallow thinking.
    let mut small = Setup::new(9, 20, 2); small.apply_mode("b4");
    let mut shallow = Setup::new(10, 20, 1); shallow.apply_mode("s634");
    // (Review: every tick did move in stage 3, by the told-water merge, which no earlier pin hit.)
    let merge = Setup::new(2, 30, 2);
    vec![
        ("village: 20 people, 2 days, every mind thinking every 4 ticks (seed 9)", run(&slow, 1, None).0.hash),
        ("village: 30 people, 2 days (seed 1)", run(&Setup::new(1, 30, 2), 1, None).0.hash),
        ("village: 30 people, 2 days, the cheap tier (seed 2)", run(&cheap, 1, None).0.hash),
        ("village: 50 people, a day, pruning on (seed 3)", run(&big, 1, None).0.hash),
        ("village: 20 people, 2 days, a big brain every 4 ticks and a small brain between (seed 9)", run(&small, 1, None).0.hash),
        ("village: 20 people, a day, every mind thinking shallowly (cut 634, seed 10)", run(&shallow, 1, None).0.hash),
        ("village: 30 people, 2 days, every tick, a told water merged into a known one (seed 2)", run(&merge, 1, None).0.hash),
    ]
}

/// Round 2, stage 5: the village through the world API (strict senses, a sense of time, theory of
/// mind, "where is X?" questions, stage 4's procedures with the principled waiter): with habits,
/// with a stranger arriving, and with Ash away a day; and the hunt valley with the principled
/// waiter. Every run on one thread (`tests/stage5.rs` checks threads and orders).
pub fn stage5_runs() -> Vec<(&'static str, u64)> {
    use crate::hunt::runs::HUNT_TICKS;
    use crate::hunt::runs4::{drive4, Arm, Case4};
    use crate::village::runs::{run, Setup};
    let mode = |seed: u64, n: usize, days: u32, m: &str| { let mut s = Setup::new(seed, n, days); s.apply_mode(m); run(&s, 1, None).0.hash };
    let mut planned = Case4::new(2, 1, Arm::Planned, true); planned.principled = true;
    let order: Vec<usize> = (0..4).collect();
    vec![
        ("stage 5: 12 people, 5 days, with habits (seed 1)", mode(1, 12, 5, "s5+habits")),
        ("stage 5: 12 people, 5 days, a stranger arrives on day 3 (seed 2)", mode(2, 12, 5, "s5+stranger")),
        ("stage 5: 12 people, 3 days, Ash away on day 1, hunting alone (seed 3)", mode(3, 12, 3, "s5+away1+alone")),
        ("stage 5: a planned hunt, the waiter expecting the driven deer (seed 2)", drive4(&planned, 1, &order, HUNT_TICKS)),
    ]
}

/// Round 2, stage 6: stage 5's leak fixes (the light's sleepiness, newcomers founded not knowing
/// where anyone is), and a short year in three villages (seasons, three villages of four, far
/// places known). Every run on one thread (`tests/year.rs` checks threads and orders).
pub fn year_runs() -> Vec<(&'static str, u64)> {
    use crate::village::runs::{run, Setup};
    use crate::village::year::{run_measured, YearSetup};
    let mode = |seed: u64, n: usize, days: u32, m: &str| { let mut s = Setup::new(seed, n, days); s.apply_mode(m); run(&s, 1, None).0.hash };
    let year = |seed: u64, days: u32, m: &str| { let mut s = YearSetup::new(seed, days); s.apply_mode(m); run_measured(&s, 1, None, false).0.hash };
    vec![
        ("stage 6: stage 5's stranger with the leaks fixed, 12 people, 5 days (seed 2)", mode(2, 12, 5, "s5+stranger+fix")),
        ("stage 6: a year's first 3 days, three villages of 5 (seed 1)", year(1, 3, "s5+n5")),
        ("stage 6: 3 days, three villages of 4, fluency off (seed 2)", year(2, 3, "s5+n4+nofluency")),
    ]
}

/// Round 3: a repeated telling grounds once (11.1), a thing in sight is an option (11.2 C), and
/// the bounded fluency rule (11.3 B), together (`r3`): stage 5's village, and a short year in
/// three villages with fluency bounded and off. Every run on one thread (`tests/round3.rs` checks
/// threads and orders).
pub fn round3_runs() -> Vec<(&'static str, u64)> {
    use crate::village::runs::{run, Setup};
    use crate::village::year::{run_measured, YearSetup};
    let mode = |seed: u64, n: usize, days: u32, m: &str| { let mut s = Setup::new(seed, n, days); s.apply_mode(m); run(&s, 1, None).0.hash };
    let year = |seed: u64, days: u32, m: &str| { let mut s = YearSetup::new(seed, days); s.apply_mode(m); run_measured(&s, 1, None, false).0.hash };
    vec![
        ("round 3: stage 5's village of 12, 5 days, r3 (seed 1)", mode(1, 12, 5, "s5+r3")),
        ("round 3: a year's first 3 days, three villages of 5, r3 (seed 1)", year(1, 3, "s5+r3+n5")),
        ("round 3: 3 days, three villages of 4, r3, fluency off (seed 2)", year(2, 3, "s5+r3+n4+nofluency")),
    ]
}

/// Habits S1 and S2: stage 5's village with round 3's `once` and `sight` (fluency as it was), with
/// the hand-written habits as big nodes (`hb`), with thought chains recorded (`chains`), and a
/// short year in three villages with both. Every run on one thread (`tests/habits_s1.rs` checks
/// threads and orders).
/// Habits S3: listening and felt units (12.7, 12.9), passive rhythms (12.8), habits grown in
/// sleep, and a habit standing in for part of a think. (Run hashes: pinned in `tests/habits_s3.rs`,
/// compared native against wasm32 in `tests/determinism.rs`.)
pub fn habits_s3_runs() -> Vec<(&'static str, u64)> {
    use crate::village::runs::{run, Setup};
    use crate::village::year::{run_measured, YearSetup};
    let mode = |seed: u64, n: usize, days: u32, m: &str| { let mut s = Setup::new(seed, n, days); s.apply_mode(m); run(&s, 1, None).0.hash };
    let year = |seed: u64, days: u32, m: &str| { let mut s = YearSetup::new(seed, days); s.apply_mode(m); run_measured(&s, 1, None, false).0.hash };
    vec![
        ("habits S3: village of 12, 5 days, S1's habits in felt units, listening (seed 1)", mode(1, 12, 5, "s5+once+sight+hb2")),
        ("habits S3: village of 12, 5 days, passive rhythms, chains recorded (seed 2)", mode(2, 12, 5, "s5+once+sight+rh+chains")),
        ("habits S3: village of 12, 14 days, rhythms, habits grown in sleep (seed 2)", mode(2, 12, 14, "s5+once+sight+rh+grow")),
        ("habits S3: village of 12, 10 days, rhythms, grown and S1's, standing in for thinks (seed 4)", mode(4, 12, 10, "s5+once+sight+rh+grow+hb2+skip")),
        ("habits S3: a year's first 3 days, three villages of 5, rhythms, grown and S1's (seed 1)", year(1, 3, "s5+once+sight+rh+grow+hb2+n5")),
        // Stage C (12.10, 12.14): bare rhythms, consequences others perceive, no credit rules, grown habits.
        ("habits stage C: village of 12, 14 days, bare rhythms, consequences, no credit rules, grown (seed 2)", mode(2, 12, 14, "s5+once+sight+rh0+cons+free+grow")),
        // Stage D (12.16, 12.17, 12.19, 12.20): thinks end once settled, habits stored, feeling
        // judged, seeds that drift; all four on stage C's village, and a year's start.
        ("habits stage D: village of 12, 14 days, stage C with settle, stored, judged, seeds (seed 2)", mode(2, 12, 14, "s5+once+sight+rh0+cons+free+grow+settle+stored+judged+seeds")),
        ("habits stage D: a year's first 3 days, three villages of 5, stage C with all four (seed 1)", year(1, 3, "s5+once+sight+rh0+cons+free+grow+settle+stored+judged+seeds+n5")),
        // Stage E (12.21–12.24): acting without thinking, kept at a distance, body clocks, values
        // drifting with people (with seeds); and a year's start.
        ("habits stage E: village of 12, 14 days, stage C with clear, distance, clock, seeds, mimic (seed 2)", mode(2, 12, 14, "s5+once+sight+rh0+cons+free+grow+clear+distance+clock+seeds+mimic")),
        ("habits stage E: a year's first 3 days, three villages of 5, the same (seed 1)", year(1, 3, "s5+once+sight+rh0+cons+free+grow+clear+distance+clock+seeds+mimic+n5")),
    ]
}

pub fn habits_s1_runs() -> Vec<(&'static str, u64)> {
    use crate::village::runs::{run, Setup};
    use crate::village::year::{run_measured, YearSetup};
    let mode = |seed: u64, n: usize, days: u32, m: &str| { let mut s = Setup::new(seed, n, days); s.apply_mode(m); run(&s, 1, None).0.hash };
    let year = |seed: u64, days: u32, m: &str| { let mut s = YearSetup::new(seed, days); s.apply_mode(m); run_measured(&s, 1, None, false).0.hash };
    vec![
        ("habits S1: stage 5's village of 12, 5 days, once, sight, habits as nodes (seed 1)", mode(1, 12, 5, "s5+once+sight+hb")),
        ("habits S2: stage 5's village of 12, 5 days, once, sight, chains recorded (seed 2)", mode(2, 12, 5, "s5+once+sight+chains")),
        ("habits S1+S2: a year's first 3 days, three villages of 5, once, sight, both (seed 1)", year(1, 3, "s5+once+sight+hb+chains+n5")),
        // (Review finding 11) the reversed links, and the food habit alone with nothing given to the mind.
        ("habits S1: stage 5's village of 12, 5 days, links out of the habit (seed 3)", mode(3, 12, 5, "s5+once+sight+hbout")),
        ("habits S1: 12, 5 days, the food habit alone, no push, no cue (seed 4)", mode(4, 12, 5, "s5+once+sight+hb-fed+nopush+nocue")),
    ]
}

/// Long sims' checkpoints: the bytes of a checkpoint, and a run resumed from it. Native and wasm32
/// must agree on both (the file is the same on every machine).
pub fn checkpoint_runs() -> Vec<(&'static str, u64)> {
    use crate::long::checkpoint::{advance, load, save, RunSpec};
    use crate::people::scenarios::DAY;
    let spec = RunSpec::new("s5+once+sight+rh0+cons+free+grow+clear+distance+clock+seeds+mimic", 2, 12, 5);
    let s = spec.setup();
    let mut v = spec.build();
    advance(&mut v, &s, 3 * DAY, 1);
    let b = save(&spec, &mut v, &[7, -7]);
    let mut h = crate::rng::StateHasher::new(0xc4);
    std::hash::Hasher::write(&mut h, &b);
    let bytes = std::hash::Hasher::finish(&h);
    let mut l = load(&b).expect("the checkpoint loads");
    advance(&mut l.valley, &s, 2 * DAY, 1);
    vec![
        ("checkpoint: the file of stage E's village of 12 after 3 days (seed 2)", bytes),
        ("checkpoint: that file loaded and run 2 more days", l.valley.state_hash()),
    ]
}

/// The stand-in world (`wild`): a small world of two villages of 8 and a wanderer for a day, today's
/// coarse tick and the event-driven schedule. One thread (`tests/wild.rs` checks threads and orders).
pub fn wild_runs() -> Vec<(&'static str, u64)> {
    use crate::wild::sim::{Sim, Spec};
    let run = |mode: &str| { let mut s = Sim::build(&Spec::new(mode, 3, 1)); s.run_days(1, 1); s.state_hash() };
    vec![
        ("stand-in world: two villages of 8 and a wanderer, a day, coarse (seed 3)", run("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1")),
        ("stand-in world: the same, event-driven (seed 3)", run("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+events")),
        ("stand-in world, note 03: corrections and seeded know-how, coarse (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}", crate::wild::sim::NOTE3))),
        ("stand-in world, note 03: the same, the arousal schedule (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+arousal", crate::wild::sim::NOTE3))),
        ("stand-in world, note 04: mode R2 (R and its fixes), coarse (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4))),
        ("stand-in world, note 04: mode R2, the arousal schedule with its fixes (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+arousal2", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4))),
        ("stand-in world, note 05: mode R3 (R2 and its fixes), the arousal schedule (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5))),
        ("stand-in world, note 05: mode R3, coarse (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5))),
        ("stand-in world, note 06: mode R4 (R3, births, winter, lethal needs), the arousal schedule, 24 slots, births by a daily chance of 1 in 2 (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6))),
        ("stand-in world, note 06: mode R4, coarse, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6))),
        ("stand-in world, note 07: mode R5 (R4 and the fixes after its review), the arousal schedule, 24 slots, births by a daily chance of 1 in 2 (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7))),
        ("stand-in world, note 07: mode R5, coarse, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7))),
        ("stand-in world, note 08: mode R6 (R5 and the fixes after its review), the arousal schedule, 24 slots, births by a daily chance of 1 in 2 (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8))),
        ("stand-in world, note 08: mode R6, coarse, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8))),
        ("stand-in world, note 09: mode R7 (R6 and the fixes after its review), the arousal schedule, 24 slots, births by a daily chance of 1 in 2 (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9))),
        ("stand-in world, note 09: mode R7, coarse, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9))),
        ("stand-in world, note 09: mode R7B (R7 with range2 for range), the arousal schedule, 24 slots, births by a daily chance of 1 in 2 (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9B))),
        ("stand-in world, note 09: mode R7B, coarse, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9B))),
        ("stand-in world, note 09: mode R7D (R7B with shore3, and range3 for range2), the arousal schedule, 24 slots, births by a daily chance of 1 in 2 (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D))),
        ("stand-in world, note 09: mode R7D, coarse, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D))),
        ("stand-in world, note 10: mode R8 (R7D with range4 and floor2), the arousal schedule, 24 slots, births by a daily chance of 1 in 2 (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10))),
        ("stand-in world, note 10: mode R8, coarse, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10))),
        ("stand-in world, note 10: mode R8B (R8 with range5), the arousal schedule, 24 slots, births by a daily chance of 1 in 2 (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B))),
        ("stand-in world, note 10: mode R8B, coarse, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B))),
        ("stand-in world, note 11: mode R9 (R8B with range6, shore4, floor3 and range7), the arousal schedule, 24 slots, births by a daily chance of 1 in 2 (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES11))),
        ("stand-in world, note 11: mode R9, coarse, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES11))),
        ("stand-in world, note 11: mode R9B (R9 with range8 and heal2), the arousal schedule, 24 slots, births by a daily chance of 1 in 2 (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES11B))),
        ("stand-in world, note 11: mode R9B, coarse, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES11B))),
        ("stand-in world, note 12: mode R10 (R9B with store4, range9, open4 and floor4), the arousal schedule, 24 slots, births by a daily chance of 1 in 2 (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES12))),
        ("stand-in world, note 12: mode R10, coarse, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES12))),
        ("stand-in world, note 12: mode R10B (R10 with store5), the arousal schedule, 24 slots, births by a daily chance of 1 in 2 (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES12B))),
        ("stand-in world, note 12: mode R10B, coarse, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES12B))),
        ("stand-in world, note 13: trial arm T-think (R10B, acting without thinking when the choice is clear), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+clear", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES12B))),
        ("stand-in world, note 13: trial arm T-grownull (R10B, habits grown from a random part of the day), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+grownull", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES12B))),
        ("stand-in world, note 13: trial arm T-shadow (R10B, habits' pushes and cues withheld), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+nopush+nocue", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES12B))),
        ("stand-in world, note 14: mode R11 (R10B with yield5, range10, sight5, floor5 and hstats), the arousal schedule, 24 slots, births by a daily chance of 1 in 2 (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES13))),
        ("stand-in world, note 14: mode R11, coarse, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES13))),
        ("stand-in world, note 14: trial arm T2-think (R11, acting without thinking when the choice is clear), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+clear", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES13))),
        ("stand-in world, note 14: trial arm T2-grownull (R11, habits grown from a random part of the day), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+grownull", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES13))),
        ("stand-in world, note 14: trial arm T2-shadow (R11, habits' pushes and cues withheld), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+nopush+nocue", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES13))),
        ("stand-in world, note 15: mode R12 (R11 with carry2, shore5 and blocked2), the arousal schedule, 24 slots, births by a daily chance of 1 in 2 (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 15: mode R12, coarse, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+{}+{}+{}+{}+{}+{}+cap24+bfast", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 15: trial arm T3-think (R12, acting without thinking when the choice is clear), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+clear", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 15: trial arm T3-grownull (R12, habits grown from a random part of the day), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+grownull", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 15: trial arm T3-shadow (R12, habits' pushes and cues withheld), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+nopush+nocue", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 16: trial arm T3-avoid (R12, cue-keyed fear), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+fear", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 16: trial arm T3-avoidnull (R12, fear credited to random recent sights), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+fearnull", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 16: trial arm T3-bfire (R12, belief-fire seeded in half the villages), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+bfire", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 16: trial arm T3-bfast (R12, belief-fast seeded in half the villages), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+bfasting", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 16: trial arm T3-all (R12, fear, belief-fire and belief-fast), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+fear+bfire+bfasting", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 17: trial arm T3-fast2 (R12, belief-fast2: disgust and guilt in a fasting season), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+fast2", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 17: trial arm T3-all2 (R12, fear, belief-fire and belief-fast2), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+fear+bfire+fast2", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 17: T3-fast2 with its fasting season from day 0 (in season throughout), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+fast2+fastfrom0", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 18: trial arm T3-fast3 (R12, belief-fast3: the fasting time a node in the mind, the feeling learnt and losable), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+fast3", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 18: trial arm T3-all3 (R12, fear, belief-fire and belief-fast3), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+fear+bfire+fast3", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 18: T3-fast3 with its fasting window from day 0, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+fast3+fastfrom0", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 18: T3-fast3mix (one village mixed) with its fasting window from day 0, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+fast3+fastmix+fastfrom0", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 19: trial arm T3-fast4 (R12, belief-fast3 with fix A: a link held on any day both its ideas are on the mind), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+fast4", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 19: trial arm T3-all4 (R12, fear, belief-fire and belief-fast3 with fix A), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+fear+bfire+fast4", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 19: T3-fast4 with its fasting window from day 0, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+fast4+fastfrom0", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, note 19: T3-fast4mix (one village mixed) with its fasting window from day 0, the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+fast4+fastmix+fastfrom0", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, the walking fix: R12 with seen2 (not seeing isn't missing), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "seen2"))),
        ("stand-in world, the walking fix: R12 with search2 (a nearer search that gives up sooner), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "search2"))),
        ("stand-in world, the walking fix: R12 with hunters4 (an idle hunter rests in the afternoon), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "hunters4"))),
        ("stand-in world, the walking fix: R12 with want2 (a puzzle grows only about what I want), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "want2"))),
        ("stand-in world, the walking fix: trial arm T3-base2 (R12 with want2 and hunters4), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, crate::wild::sim::WALK2))),
        ("stand-in world, decision 22.11: R12 with forage1 (a hungry mind goes where it expects food), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "forage1"))),
        ("stand-in world, decision 22.11: R12 with hunters4 and huntcap (an idle hunter's ground within a day's round trip), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "hunters4+huntcap"))),
        ("stand-in world, decision 22.11: R12 with woodnear (wood from the nearest stand, a full load), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "woodnear"))),
        ("stand-in world, decision 22.11: trial arm T3-base3 (T3-base2 with forage1, seen2, search2, huntcap and woodnear), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1)))),
        ("stand-in world, the follow-ups to 22.11: R12 with wander2 (a wanderer walks to the camp it knows), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "wander2"))),
        ("stand-in world, the follow-ups to 22.11: R12 with nuttell (nut trees by sight and telling at the hut), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "nuttell"))),
        ("stand-in world, the follow-ups to 22.11: R12 with herdtell (herd grounds told by an older hunter or seen), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "herdtell"))),
        ("stand-in world, the follow-ups to 22.11: R12 with forage1 and teach (a mother tells her child of her food places), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "forage1+teach"))),
        ("stand-in world, the follow-ups to 22.11: R12 with found2 (founders' far knowledge from a founding walk), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "found2"))),
        ("stand-in world, the follow-ups to 22.11: trial arm T3-base4 (T3-base3 with wander2, nuttell, herdtell, teach and found2), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1)))),
        ("stand-in world, the wood rule: R12 with wood2 (wood near camp, on the way home, and a wood run only when the stack is low), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "wood2"))),
        ("stand-in world, the wood rule: trial arm T3-base5 (T3-base4 with wood2), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+wood2", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1)))),
        ("stand-in world, place words by showing: R12 with words2 (newborns start with the hut's words; a mother names landmarks to her child), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "words2"))),
        ("stand-in world, place words by showing: trial arm T3-base6 (T3-base4 with words2), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1)))),
        ("stand-in world, the fixes: R12 with store6 (fire-tenders join the store only when the hearth needs nothing), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "store6"))),
        ("stand-in world, the fixes: R12 with words3 (place words corrected over showings, followed in view, landmarks matched by extent), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "words3"))),
        ("stand-in world, the fixes: trial arm T3-base7 (T3-base6 with store6 and words3), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1)))),
        ("stand-in world, the store recruits: R12 with store7 (an adult whose own job's stock is at its goal takes up the autumn store's shortfall ahead of that job's practice), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "store7"))),
        ("stand-in world, the store recruits: trial arm T3-base8 (T3-base7 with store7), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1)))),
        ("stand-in world, made places stay known when empty: R12 with made1 (a store seen holding water is remembered as a store, so a drained store stays in its carriers' maps), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "made1"))),
        ("stand-in world, made places stay known when empty: trial arm T3-base9 (T3-base8 with made1), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1)))),
        ("stand-in world, the vital-rate fixes: R12 with handover (children fed a falling share from 8 to 14), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "handover"))),
        ("stand-in world, the vital-rate fixes: R12 with senesce (old age a Gompertz hazard fitted to foragers), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "senesce"))),
        ("stand-in world, the vital-rate fixes: R12 with fecund (a fitted fertility curve by age, times energy status), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "fecund"))),
        ("stand-in world, the vital-rate fixes: R12 with unshield (care without rule-made immunity: held children warmed through the skin, small children killed in fewer strikes), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, "unshield"))),
        ("stand-in world, the vital-rate fixes: trial arm T3-base10 (T3-base9 with handover, senesce, fecund and unshield), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1, crate::wild::sim::VITAL1)))),
        ("stand-in world, the thirst fix: R12 with harm1 (the felt needs track the body to its lethal limits, one scale of time left past the old cap), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, crate::wild::sim::HARM1))),
        ("stand-in world, the thirst fix: trial arm T3-base11 (T3-base10 with harm1), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1+{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1, crate::wild::sim::VITAL1, crate::wild::sim::HARM1)))),
        ("stand-in world, the pull past the cap: R12 with harm1 and harm2 (a need past the cap never stands still: a place seen empty stops counting, the nearest believed source in the walking time left, else a search), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, crate::wild::sim::HARM1, crate::wild::sim::HARM2))),
        ("stand-in world, the pull past the cap: trial arm T3-base12 (T3-base11 with harm2), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1+{}+{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1, crate::wild::sim::VITAL1, crate::wild::sim::HARM1, crate::wild::sim::HARM2)))),
        ("stand-in world, the search held: R12 with harm1, harm2 and harm3 (a search past the cap, once begun, holds against the mind's ordinary walks), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}+{}+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, crate::wild::sim::HARM1, crate::wild::sim::HARM2, crate::wild::sim::HARM3))),
        ("stand-in world, the search held: trial arm T3-base13 (T3-base12 with harm3), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1+{}+{}+{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1, crate::wild::sim::VITAL1, crate::wild::sim::HARM1, crate::wild::sim::HARM2, crate::wild::sim::HARM3)))),
        ("stand-in world, decision 24: R12 with birth24 (childbirth's risk to mother and newborn, milk only from a nursing woman under a year, an infant's death ending the birth gap), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+birth24", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, decision 24: R12 with ill24 (illness from water, food, wounds and contact through one load hook, avoidance learned from noticed cases, a labelled background), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+ill24", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, decision 24: R12 with accid24 (a labelled accident stand-in by activity), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+accid24", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, decision 24: R12 with emig24 (a labelled safety valve: young adults may leave a crowded village), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+emig24", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15))),
        ("stand-in world, decision 24: trial arm T3-d24-birth (T3-base13 with birth24), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}+birth24", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1+{}+{}+{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1, crate::wild::sim::VITAL1, crate::wild::sim::HARM1, crate::wild::sim::HARM2, crate::wild::sim::HARM3)))),
        ("stand-in world, decision 24: trial arm T3-d24 (T3-base13 with birth24, ill24, accid24 and emig24), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}+birth24+ill24+accid24+emig24", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1+{}+{}+{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1, crate::wild::sim::VITAL1, crate::wild::sim::HARM1, crate::wild::sim::HARM2, crate::wild::sim::HARM3)))),
        ("stand-in world, the walking fixes: R12 with forage1 and forage2 (the forage layer weighs a place by its expected net return per second of the trip there and home), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("forage1+{}", crate::wild::sim::FORAGE2)))),
        ("stand-in world, the walking fixes: R12 with wood3 (wood brought home by anyone passing it; a fire-tender's run waits while others bring it), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, crate::wild::sim::WOOD3))),
        ("stand-in world, the walking fixes: trial arm T3-base13n (T3-base13 with forage2), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1+{}+{}+{}+{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1, crate::wild::sim::VITAL1, crate::wild::sim::HARM1, crate::wild::sim::HARM2, crate::wild::sim::HARM3, crate::wild::sim::FORAGE2)))),
        ("stand-in world, the walking fixes: trial arm T3-base13w (T3-base13 with wood3), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1+{}+{}+{}+{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1, crate::wild::sim::VITAL1, crate::wild::sim::HARM1, crate::wild::sim::HARM2, crate::wild::sim::HARM3, crate::wild::sim::WOOD3)))),
        ("stand-in world, the walking fixes: trial arm T3-base13nw (T3-base13 with forage2 and wood3), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1+{}+{}+{}+{}+{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1, crate::wild::sim::VITAL1, crate::wild::sim::HARM1, crate::wild::sim::HARM2, crate::wild::sim::HARM3, crate::wild::sim::FORAGE2, crate::wild::sim::WOOD3)))),
        ("stand-in world, the walking fixes: R12 with forage1 and forage3 (the forage layer weighs a place by its expected net return per second of the trip there and back), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("forage1+{}", crate::wild::sim::FORAGE3)))),
        ("stand-in world, the walking fixes: trial arm T3-base13t (T3-base13 with forage3), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1+{}+{}+{}+{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1, crate::wild::sim::VITAL1, crate::wild::sim::HARM1, crate::wild::sim::HARM2, crate::wild::sim::HARM3, crate::wild::sim::FORAGE3)))),
        ("stand-in world, the walking fixes: trial arm T3-base13tw (T3-base13 with forage3 and wood3), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1+{}+{}+{}+{}+{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1, crate::wild::sim::VITAL1, crate::wild::sim::HARM1, crate::wild::sim::HARM2, crate::wild::sim::HARM3, crate::wild::sim::FORAGE3, crate::wild::sim::WOOD3)))),
        ("stand-in world, the child's larder and day stages: R12 with larder8 (a child fed at its larder from the store kept for winter learns the store is food for it), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, crate::wild::sim::LARDER8))),
        ("stand-in world, the child's larder and day stages: R12 with wander2 and stage2 (wanderers walk their round in day stages), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("wander2+{}", crate::wild::sim::STAGE2)))),
        ("stand-in world, the child's larder and day stages: trial arm T3-base13c (T3-base13 with larder8), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1+{}+{}+{}+{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1, crate::wild::sim::VITAL1, crate::wild::sim::HARM1, crate::wild::sim::HARM2, crate::wild::sim::HARM3, crate::wild::sim::LARDER8)))),
        ("stand-in world, the child's larder and day stages: trial arm T3-base13s (T3-base13 with stage2), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1+{}+{}+{}+{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1, crate::wild::sim::VITAL1, crate::wild::sim::HARM1, crate::wild::sim::HARM2, crate::wild::sim::HARM3, crate::wild::sim::STAGE2)))),
        ("stand-in world, the child's larder and day stages: trial arm T3-base13cs (T3-base13 with larder8 and stage2), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1+{}+{}+{}+{}+{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1, crate::wild::sim::VITAL1, crate::wild::sim::HARM1, crate::wild::sim::HARM2, crate::wild::sim::HARM3, crate::wild::sim::LARDER8, crate::wild::sim::STAGE2)))),
        ("stand-in world, the child's larder and day stages: R12 with near3 (a child of 3 to 5 kept within 100 m of an adult), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, crate::wild::sim::NEAR3))),
        ("stand-in world, the child's larder and day stages: trial arm T3-base13k (T3-base13 with near3), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1+{}+{}+{}+{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1, crate::wild::sim::VITAL1, crate::wild::sim::HARM1, crate::wild::sim::HARM2, crate::wild::sim::HARM3, crate::wild::sim::NEAR3)))),
        ("stand-in world, the child's larder and day stages: trial arm T3-base13ck (T3-base13 with larder8 and near3), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1+{}+{}+{}+{}+{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1, crate::wild::sim::VITAL1, crate::wild::sim::HARM1, crate::wild::sim::HARM2, crate::wild::sim::HARM3, crate::wild::sim::LARDER8, crate::wild::sim::NEAR3)))),
        ("stand-in world, the walking fixes: trial arm T3-base14 (T3-base13t with maphold), the same (seed 3)", run(&format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{}+{}+{}+arousal2+{}+{}+{}+{}+{}+{}+cap24+bfast+{}", crate::wild::sim::R_PARTS, crate::wild::sim::FIXES4, crate::wild::sim::FIXES5, crate::wild::sim::FIXES6, crate::wild::sim::FIXES7, crate::wild::sim::FIXES8, crate::wild::sim::FIXES9D, crate::wild::sim::FIXES10B, crate::wild::sim::FIXES15, format!("{}+{}+{}+words2+store6+words3+store7+made1+{}+{}+{}+{}+{}+{}", crate::wild::sim::WALK2, crate::wild::sim::FORAGE1, crate::wild::sim::FOLLOW1, crate::wild::sim::VITAL1, crate::wild::sim::HARM1, crate::wild::sim::HARM2, crate::wild::sim::HARM3, crate::wild::sim::FORAGE3, crate::wild::sim::MAPHOLD)))),
    ]
}

/// `mind::Config::sleep_pace` (WO26): a drowsy fox thinking every 8 ticks naps on its burrow's
/// cell for 600 ticks, hurt at tick 150, the dog in sight at 300–304, dawn at 450; the mind's hash
/// with its count of thinks, pace off and on (48). Native and wasm32 must agree (`determinism.rs`).
pub fn sleep_pace_runs() -> Vec<(&'static str, u64)> {
    use crate::fox::world::{Kind, Place, World};
    use crate::mind::{Seen, Temperament};
    use std::hash::{Hash, Hasher};
    let run = |pace: Option<u16>| {
        let mut w = World::valley(crate::fox::scenarios::SEED);
        w.places.insert(1, Place { name: "hollow", x: 8, y: 31, home: false });
        let fox = std::sync::Arc::new(crate::fox::found::species(&w));
        let mut s = crate::fox::sim::Sim::with_fox(crate::fox::scenarios::SEED, Temperament::MEDIUM, fox);
        s.w = w;
        s.m.cfg.own_cell = true;
        s.m.cfg.sleep_pace = pace;
        s.m.every = 8;
        s.m.phase = 0;
        s.w.foxes[0].x = 8; s.w.foxes[0].y = 31;
        s.w.foxes[0].hunger = 0;
        let mut sense = s.w.sense(0);
        sense.body.drowsy = 1000;
        sense.seen.retain(|e| e.kind != Kind::Dog.k());
        let mut thinks = 0u32;
        for t in 0..600 {
            let mut x = sense.clone();
            x.tick = t;
            if t >= 150 { x.body.pain = 300; }
            if (300..305).contains(&t) { x.seen.push(Seen { id: 1, kind: Kind::Dog.k(), x: 13, y: 31, approaching: false, available: false }); }
            if t >= 450 { x.body.drowsy = 0; }
            s.m.live(&x);
            if s.m.last_think == Some(t) { thinks += 1; }
        }
        let mut h = crate::rng::StateHasher::new(0x5e);
        s.m.hash(&mut h); thinks.hash(&mut h);
        h.finish()
    };
    vec![
        ("sleep pace: a fox napping 600 ticks, thinking every 8, pace off", run(None)),
        ("sleep pace: the same, pace 48", run(Some(48))),
    ]
}

/// `mind::Config::place_cap_hard` (WO26): **the forager**, a mind that grows its own places, as
/// WO26's animals do: the fox's species without its spare slots, walking a 240 × 240 field of 900
/// berry bushes (every 8 cells) in rows 10 cells apart (its sight), 1,500 cells a day, then a
/// night; hungry every 400 ticks. The body keeps to its rows whatever the mind chooses (this is a
/// test of what it remembers), so it sees new bushes all day and learns a place at each, with
/// food expected there: the case that the soft cap (`make_room_for_place`) cannot hold.
pub mod forager {
    use crate::mind::{Mind, Seen, Sense, Body, Temperament};
    use crate::store::Runtime;
    pub const FIELD: i32 = 240;
    pub const STEP: i32 = 8;
    pub const ROW: i32 = 10;
    pub const DAY_TICKS: u32 = 1500;
    /// A forager mind: no cap (`cap` 0), the soft cap, or the hard cap (`hard`).
    pub fn mind(cap: u16, hard: bool) -> Mind<Runtime> {
        let w = crate::fox::world::World::valley(crate::fox::scenarios::SEED);
        let mut fox = crate::fox::found::species(&w);
        let n = fox.species.place_nodes.len() - fox.species.spare_places;
        fox.species.place_nodes.truncate(n);
        fox.species.spare_places = 0;
        let mut m = Mind::new(&fox.species, Temperament::MEDIUM, 0xf0a9);
        m.cfg.place_cap = cap;
        m.cfg.place_cap_hard = hard;
        m
    }
    /// Where the body is at step `g` of its walk: along a row, then back along the next.
    pub fn at(g: u32) -> (i32, i32) {
        let rows = (FIELD / ROW) as u32;
        let (r, x) = ((g / FIELD as u32) % rows, (g % FIELD as u32) as i32);
        (if r % 2 == 0 { x } else { FIELD - 1 - x }, 5 + r as i32 * ROW)
    }
    /// What the body senses at tick `t` (step `g` of the walk).
    pub fn sense(t: u32, g: u32) -> Sense {
        let (x, y) = at(g);
        let s = crate::fox::world::SIGHT;
        let mut seen = vec![];
        for j in 0..FIELD / STEP { for i in 0..FIELD / STEP {
            let (bx, by) = (4 + i * STEP, 4 + j * STEP);
            if (bx - x) * (bx - x) + (by - y) * (by - y) <= s * s { seen.push(Seen { id: 1000 + (j * (FIELD / STEP) + i) as u32, kind: crate::fox::world::Kind::Berry.k(), x: bx, y: by, approaching: false, available: true }); }
        } }
        Sense { tick: t, seed: crate::fox::scenarios::SEED, body: Body { x, y, hunger: ((t % 400) * 3).min(1000) as i32, pain: 0, asleep: false, drowsy: 0, hunger2: 0, rh: [0; 3], debt: 0, lying: false }, seen, cues: vec![], alarms: vec![], smell: vec![], worth: None }
    }
    /// Live day `d` (its ticks, then its night); `each` is called after every tick.
    pub fn day(m: &mut Mind<Runtime>, d: u32, each: &mut dyn FnMut(&Mind<Runtime>)) {
        let t0 = d * (DAY_TICKS + 1);
        for k in 0..DAY_TICKS { let s = sense(t0 + k, d * DAY_TICKS + k); m.live(&s); each(m); }
        let s = sense(t0 + DAY_TICKS, d * DAY_TICKS + DAY_TICKS - 1);
        m.night(&s);
        each(m);
    }
    /// The mind's own places: (awake, dormant).
    pub fn own_places(m: &Mind<Runtime>) -> (usize, usize) {
        let own = |pi: usize| m.place_nodes[pi] >= m.young_from;
        ((0..m.place_nodes.len()).filter(|&pi| own(pi) && m.place_learnt(pi)).count(), (0..m.place_nodes.len()).filter(|&pi| own(pi) && m.is_cold(m.place_nodes[pi])).count())
    }
}

/// `mind::Config::place_cap_hard` (WO26): the forager over 6 days with no cap, the soft cap of
/// 24 and the hard cap of 24; the mind's hash with its own places. Native and wasm32 must agree.
pub fn place_cap_runs() -> Vec<(&'static str, u64)> {
    use std::hash::{Hash, Hasher};
    let run = |cap: u16, hard: bool| {
        let mut m = forager::mind(cap, hard);
        for d in 0..6 { forager::day(&mut m, d, &mut |_| {}); }
        let mut h = crate::rng::StateHasher::new(0xb0);
        let (live, cold) = forager::own_places(&m);
        m.hash(&mut h); (live as u64, cold as u64, m.place_nodes.len() as u64).hash(&mut h);
        h.finish()
    };
    let village = |pcap: &str| { let mut s = crate::wild::sim::Sim::build(&crate::wild::sim::Spec::new(&format!("{}{pcap}", place_cap_village()), 3, 1)); s.run_days(1, 1); s.state_hash() };
    vec![
        ("place cap: the forager, 6 days, no cap", run(0, false)),
        ("place cap: the same, the soft cap of 24", run(24, false)),
        ("place cap: the same, the hard cap of 24", run(24, true)),
        ("place cap: stand-in world, trial arm T3-base14 small (two villages of 8 and a wanderer), a day, no cap (seed 3)", village("")),
        ("place cap: the same, pcap8 (seed 3)", village("+pcap8")),
    ]
}
/// Stand-in world saves (`wild::save` version 3: sparse expectation rows, no study counters): the
/// bytes of the small village under `pcap8` saved after 2 days, and that file loaded and run a
/// day more. Native and wasm32 must agree on both.
pub fn save_runs() -> Vec<(&'static str, u64)> {
    let mut s = crate::wild::sim::Sim::build(&crate::wild::sim::Spec::new(&format!("{}+pcap8", place_cap_village()), 3, 3));
    s.run_days(2, 1);
    let b = crate::wild::save::save(&mut s, &[7, -7]);
    let mut h = crate::rng::StateHasher::new(0x5a7e);
    std::hash::Hasher::write(&mut h, &b);
    let bytes = std::hash::Hasher::finish(&h);
    let mut l = crate::wild::save::load(&b).expect("the save loads").sim;
    l.run_days(1, 1);
    vec![
        ("save: the file of the small village under pcap8 after 2 days (seed 3, version 6)", bytes),
        ("save: that file loaded and run a day more", l.state_hash()),
    ]
}
/// The stand-in world's small T3-base14 (as in `wild_runs`), for the place cap's village runs.
pub fn place_cap_village() -> String {
    use crate::wild::sim::*;
    format!("once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES15}+cap24+bfast+{WALK2}+{FORAGE1}+{FOLLOW1}+words2+store6+words3+store7+made1+{VITAL1}+{HARM1}+{HARM2}+{HARM3}+{FORAGE3}+{MAPHOLD}")
}

/// `mind::Config::sleep_debt` (decision 25): a fox with `rest_here` at the berry bush, its body's
/// debt counted as WO26's layer counts it (a tick for each tick awake, two back for each asleep,
/// per mille of 400), for 800 ticks of a 400-tick day (drowsy 900 by night, 100 by day): hunger
/// held at 950 with nothing gained by eating, then at 400 with food always in reach; and under
/// steady stress 467 with the dog in sight. The world's and mind's hashes, off and on. Native and
/// wasm32 must agree (`determinism.rs`).
pub fn sleep_debt_runs() -> Vec<(&'static str, u64)> {
    use crate::fox::world::Kind;
    use crate::mind::Action;
    use std::hash::{Hash, Hasher};
    let run = |on: bool, at: (i32, i32), stress: Option<i32>| {
        let mut s = crate::fox::sim::Sim::new(crate::fox::scenarios::SEED);
        s.m.cfg.rest_here = true;
        s.m.cfg.sleep_debt = on;
        s.m.held.pin_stress = stress;
        s.w.foxes[0].x = at.0; s.w.foxes[0].y = at.1;
        let mut awake = 400i32;
        for t in 0..800u32 {
            s.w.foxes[0].hunger = if stress.is_some() { 0 } else if t < 400 { 950 } else { 400 };
            for e in s.w.entities.iter_mut().filter(|e| e.kind == Kind::Berry) { e.servings = 6; }
            s.w.pre_step();
            let mut x = s.w.sense(0);
            x.body.drowsy = if t % 400 >= 250 { 900 } else { 100 };
            x.body.debt = if on { (awake * 1000 / 400).min(1000) } else { 0 };
            let a = s.m.live(&x);
            s.w.post_step(&[a]);
            awake = if matches!(a, Action::Sleep) { (awake - 2).max(0) } else { (awake + 1).min(800) };
        }
        let mut h = crate::rng::StateHasher::new(0x5d);
        s.m.hash(&mut h); s.w.hash_into(&mut h); awake.hash(&mut h);
        h.finish()
    };
    vec![
        ("sleep debt: a fox at the berry bush, starving with no gain then fed, 800 ticks, off", run(false, (52, 8), None)),
        ("sleep debt: the same, on", run(true, (52, 8), None)),
        ("sleep debt: stress 467 with the dog in sight, 800 ticks, off", run(false, (33, 10), Some(467))),
        ("sleep debt: the same, on", run(true, (33, 10), Some(467))),
    ]
}

/// Decision 25 (`Config::stand_choice`) in the stand-in world: the small village of
/// `place_cap_village` with `pcap8` and `stand`, run to noon on day 2, when three adults fall and a
/// fourth faints for half an hour. (For `stand_runs` and `tests/stand_choice.rs`.)
pub fn stand_wild() -> (crate::wild::sim::Sim, Vec<usize>) {
    use crate::wild::sim::{Sim, Spec};
    use crate::wild::world::{DAY_S, TICK};
    let mut s = Sim::build(&Spec::new(&format!("{}+pcap8+stand", place_cap_village()), 3, 3));
    let order: Vec<usize> = (0..s.people()).collect();
    for _ in 0..(DAY_S + DAY_S / 2) / TICK { s.step(1, &order); }
    let down: Vec<usize> = (0..s.people()).filter(|&i| s.w.bodies[i].alive && s.w.adult(i)).take(4).collect();
    for &i in &down[..3] { s.w.fall(i); }
    s.w.faint(down[3], 1800);
    (s, down)
}

/// Decision 25 (`Config::stand_choice`): the people world's village (`village::stand::pinned`:
/// a fall and a faint by a bush, and the deer down), off and on, and the stand-in world's village
/// with `stand` (`stand_wild`), 3 hours on from the falls. Native and wasm32 must agree
/// (`determinism.rs`).
pub fn stand_runs() -> Vec<(&'static str, u64)> {
    let wild = { let (mut s, _) = stand_wild(); let order: Vec<usize> = (0..s.people()).collect(); for _ in 0..45 { s.step(1, &order); } s.state_hash() };
    vec![
        ("stand choice: the village, a fall and a faint by a bush and the deer down, 200 ticks, off", crate::village::stand::pinned(1, false)),
        ("stand choice: the same, on", crate::village::stand::pinned(1, true)),
        ("stand choice: the stand-in world's village, three falls and a faint at noon, 3 hours", wild),
    ]
}

/// `mind::Config::forage` (decision 25): a fox with sight options at the berry bush, its world's
/// hunger, the berries priced as a layer would (their worth rising and falling over a 97-tick
/// cycle, what each bite paid), for 800 ticks: off (the worth ignored), and on. The world's and
/// mind's hashes, and the expected rate. Native and wasm32 must agree (`determinism.rs`).
pub fn forage_runs() -> Vec<(&'static str, u64)> {
    use crate::fox::world::Kind;
    use crate::mind::{Action, Forage, Worth};
    use std::hash::{Hash, Hasher};
    let run = |on: bool, looks: bool| {
        let mut s = crate::fox::sim::Sim::new(crate::fox::scenarios::SEED);
        s.m.cfg.sight_options = true;
        // (`mind::Config::new_ground`: the bush is grazed down for half of every 200 ticks, so it goes looking and comes back.)
        s.m.cfg.new_ground = looks.then_some(crate::ground::NewGround { stay: 40, sight: 6, fade: crate::ground::Fade::Half(500), hope: 600, again: 200 });
        s.m.cfg.forage = on.then_some(Forage { span: 200, floor: 40, harm_settles: true });
        s.w.foxes[0].x = 52; s.w.foxes[0].y = 8;
        let worth = |t: u32| if looks && t % 200 >= 100 { 0 } else { 200 + (t % 97) as i64 * 15 };
        let mut prev = Action::Stay;
        for t in 0..800u32 {
            for e in s.w.entities.iter_mut().filter(|e| e.kind == Kind::Berry) { e.servings = 6; }
            s.w.pre_step();
            let mut x = s.w.sense(0);
            let of = x.seen.iter().filter(|e| e.id == 3).map(|e| (e.id, worth(t))).collect();
            x.worth = Some(Worth { of, got: matches!(prev, Action::Eat { entity: 3 }).then(|| worth(t.saturating_sub(1))),
                trip: looks.then(|| crate::ground::Trip { cost: 900, time: 700, home: (t >= 400).then_some((40, 12, 14)), sight: 6, size: (64, 64), fleeting: None }) });
            prev = s.m.live(&x);
            s.w.post_step(&[prev]);
        }
        let mut h = crate::rng::StateHasher::new(0xf0);
        s.m.hash(&mut h); s.w.hash_into(&mut h); s.m.forage_rate.hash(&mut h);
        h.finish()
    };
    vec![
        ("forage: a fox at the berry bush, the berries priced, 800 ticks, off", run(false, false)),
        ("forage: the same, on", run(true, false)),
        ("forage: the same, and it goes looking (new_ground)", run(true, true)),
    ]
}

/// `mind::Config::night_fade`: the forager (`forager`, fading 50 per mille a night) over 4 days,
/// sleeping each night as one bout, and in two (a mid-day nap of half a day's worth as well):
/// off (the nap is a second night's fading), and on (`DAY_TICKS + 1` ticks a night's worth, so
/// the two bouts are one night). The mind's hash and its nights. Native and wasm32 must agree
/// (`determinism.rs`).
pub fn night_fade_runs() -> Vec<(&'static str, u64)> {
    use std::hash::{Hash, Hasher};
    let run = |on: bool, naps: bool| {
        let mut m = forager::mind(0, false);
        for f in m.cfg.own_fade.iter_mut() { *f = 50; }
        m.cfg.night_fade = on.then_some(forager::DAY_TICKS + 1);
        let day = forager::DAY_TICKS;
        for d in 0..4 {
            let t0 = d * (day + 1);
            for k in 0..day {
                let s = forager::sense(t0 + k, d * day + k); m.live(&s);
                if naps && k == day / 2 { m.night(&s); }
            }
            m.night(&forager::sense(t0 + day, d * day + day - 1));
        }
        let mut h = crate::rng::StateHasher::new(0xdf);
        m.hash(&mut h); m.nights.hash(&mut h);
        h.finish()
    };
    vec![
        ("night fade: the forager, 4 days, a night a day, off", run(false, false)),
        ("night fade: the same, with a nap at noon, off", run(false, true)),
        ("night fade: the forager, 4 days, a night a day, on", run(true, false)),
        ("night fade: the same, with a nap at noon, on", run(true, true)),
    ]
}
