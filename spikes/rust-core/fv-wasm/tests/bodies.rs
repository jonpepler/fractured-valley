//! People in the sandbox (WO24's fv-body, behind the `bodies` feature): a
//! placed person shows up to be drawn, walks where they're sent, and the
//! books stay exact throughout.
#![cfg(feature = "bodies")]

use fv_wasm::sandbox::Sandbox;

fn check(s: &Sandbox, what: &str) {
    assert_eq!((s.sim().energy_gap(), s.sim().mass_gap()), (0, 0), "{what}: books at tick {}", s.sim().world.tick);
    assert!(s.sim().first_impossible().is_none(), "{what}: impossible at tick {}: {:?}", s.sim().world.tick, s.sim().first_impossible());
}

#[test]
fn a_placed_person_is_drawn_and_walks_where_sent() {
    let mut s = Sandbox::new("ground", 24, 24, 24, 3).unwrap();
    assert!(!s.walk_to(18, 6, false), "no one to send yet");
    s.step(2);
    let id = s.place_body(6, 6, 23, "person");
    let start = s.living_now().figures.iter().find(|f| f.id as u32 == id).expect("the person is drawn").at;
    assert!(s.walk_to(18, 6, false));
    for _ in 0..200 { s.step(1); check(&s, "walking") }
    let l = s.living_now();
    assert_eq!(l.figures.len(), 1);
    let at = l.figures[0].at;
    assert!(at[0] > start[0] + 3.0, "walked towards +x: {start:?} → {at:?}");
    assert!((at[1] - start[1]).abs() < 1.5, "kept to the line: {start:?} → {at:?}");
    // The bytes for the screen carry them.
    assert!(s.living().len() > 60);
}

/// Sent to a cell, a person walks to that cell's middle, in metres
/// whatever the cell's size (the 5 cm sweep, 28 Dec 2026: before, a goal of
/// 10 cm a cell sent them twice as far at 5 cm).
#[test]
fn a_person_sent_to_a_cell_stops_in_it() {
    let cell_m = fv_core::substance::CELL_MM as f32 / 1_000.0;
    let mut s = Sandbox::new("ground", 32, 32, 24, 3).unwrap();
    s.step(2);
    s.place_body(4, 8, 23, "person");
    // 0.6 m east of where they stand.
    let goal = 4 + (600 / fv_core::substance::CELL_MM) as i32;
    assert!(s.walk_to(goal, 8, false));
    for _ in 0..200 { s.step(1); check(&s, "walking") }
    let at = s.living_now().figures[0].at;
    let (x_m, want_m) = (at[0] * cell_m, (goal as f32 + 0.5) * cell_m);
    assert!((x_m - want_m).abs() < 0.2, "sent to {want_m:.2} m east, stopped at {x_m:.2} m");
}

#[test]
fn the_same_clicks_give_the_same_walk() {
    let run = || {
        let mut s = Sandbox::new("ground", 16, 16, 24, 1).unwrap();
        s.step(1);
        s.place_body(4, 4, 23, "person");
        s.walk_to(12, 10, true);
        for _ in 0..80 { s.step(1); }
        (s.hash(), s.living_now().figures[0].at)
    };
    assert_eq!(run(), run());
}

/// A person who dies lies as flesh, and rot takes it from there, with the
/// books exact all the way.
#[cfg(feature = "rot")]
#[test]
fn a_person_who_dies_lies_as_flesh_and_rots() {
    let mut s = Sandbox::new("ground", 24, 24, 24, 3).unwrap();
    assert!(!s.body_dies(), "no one to die yet");
    s.step(2);
    s.place_body(12, 12, 23, "person");
    for _ in 0..20 { s.step(1); check(&s, "standing") }
    assert!(s.body_dies());
    check(&s, "the death");
    assert_eq!(s.living_now().figures.len(), 1, "drawn coming down");
    assert!(!s.body_dies(), "no one left to die");
    let mut ticks = 0;
    while !s.living_now().figures.is_empty() { s.step(1); ticks += 1; check(&s, "coming down"); assert!(ticks < 80) }
    assert!(ticks > 10, "not at once: {ticks} ticks");
    let subs = &s.sim().world.subs;
    let n = s.sim().world.cells.iter().filter(|c| fv_rot::subs::is_tissue(subs, c.substance)).count();
    assert!(n > 10, "a body's worth of flesh cells: {n}");
    let tracked = s.rot().expect("rot started").patches.len();
    assert!(tracked >= n, "rot tracks every flesh cell: {tracked} of {n}");
    for _ in 0..10 { s.step(1); check(&s, "rotting ticks") }
    assert!(s.advance_rot(86_400.0 * 3.0));
    check(&s, "three days on");
}

/// Rain falls on a body in the open as the days go by, the plants' own rain
/// (rot first, then the plants, as the page does), with the books exact.
#[cfg(all(feature = "rot", feature = "plants"))]
#[test]
fn rain_falls_on_a_body_lying_in_the_open() {
    let mut s = Sandbox::new("ground", 24, 24, 24, 3).unwrap();
    s.place_body(12, 12, 23, "person");
    s.step(20);
    assert!(s.body_dies());
    let mut wet = Vec::new();
    for _ in 0..3 {
        for _ in 0..4 { assert!(s.advance_rot(7.0 * 86_400.0)); }
        check(&s, "four weeks of rot");
        assert!(s.grow_days(28));
        check(&s, "and of plants");
        let r = s.rot().unwrap();
        wet.push(r.wetted + r.watered);
        assert_eq!(r.days_last(), 0, "given its days and no more");
        assert_eq!(s.rain_day(), s.flora().unwrap().day, "the body and the plants have had the same days");
    }
    eprintln!("rain on the body and into the soil under it: {:?} kg", wet.iter().map(|w| w / 1_000_000_000).collect::<Vec<_>>());
    assert!(wet[0] > 0 && wet[1] > wet[0] && wet[2] > wet[1]);
}

/// In the generated valley a body lies only on ground held at 10 cm: the
/// death on 40 cm ground asks the engine to refine the bricks round it
/// (at a coarse step's boundary), then comes; rot takes the flesh, and the
/// books stay exact throughout.
#[cfg(feature = "rot")]
#[test]
fn a_person_dies_in_the_valley_once_the_ground_is_refined() {
    let mut s = Sandbox::generated(16, 7).unwrap();
    s.step(2);
    let (x, y) = (s.sim().world.nx as i32 / 2, s.sim().world.ny as i32 / 2);
    s.place_body(x, y, s.sim().world.nz as i32 - 1, "person");
    for _ in 0..10 { s.step(1); check(&s, "standing") }
    // (The cell they stand in, by the figure: world cells.)
    let at = s.living_now().figures[0].at;
    assert!(s.body_dies(), "the death in the valley is under way");
    check(&s, "asked");
    let mut ticks = 0;
    while !s.living_now().figures.is_empty() {
        s.step(1); ticks += 1;
        check(&s, "waiting for the ground");
        assert!(ticks < 120, "the death came within a few coarse steps of coming down");
    }
    // The brick they stood on was the one refined for them, whatever the
    // cell's size (its key from their place in micrometres).
    let b = fv_core::world::B as f32;
    let under = [(at[0] / b) as i32, (at[1] / b) as i32, ((at[2] - 0.5) / b).floor() as i32];
    assert!(fv_wasm::valley::fine(s.sim(), under), "the brick under them, {under:?}, is at 10 cm");
    let n = s.rot().expect("rot started").patches.keys().filter(|at| fv_rot::subs::is_tissue(&s.sim().world.subs, s.sim().world.get(at[0], at[1], at[2]).substance)).count();
    assert!(n > 10, "rot has the body: {n} flesh cells, after {ticks} ticks");
    for _ in 0..5 { s.step(1); check(&s, "rotting") }
    assert!(s.advance_rot(7.0 * 86_400.0));
    check(&s, "a week on");
}

/// A body turned to flesh is drawn as lit in its first view as in the next
/// ones, before any light of the simulation's has reached it: on ground just
/// refined for it, and on ground refined long before (where the simulation's
/// own light is what is drawn).
#[cfg(feature = "rot")]
#[test]
fn the_dead_in_the_valley_are_never_drawn_black() {
    let mut s = Sandbox::generated(16, 7).unwrap();
    s.step(2);
    let (x, y, top) = (s.sim().world.nx as i32 / 2, s.sim().world.ny as i32 / 2, s.sim().world.nz as i32 - 1);
    let mut before: Vec<[usize; 3]> = Vec::new();
    for (who, x) in [("the first", x), ("the second, beside them", x - 12)] {
        s.place_body(x, y, top, "person");
        s.step(10);
        assert!(s.body_dies(), "{who}");
        let mut ticks = 0;
        while !s.living_now().figures.is_empty() { s.step(1); ticks += 1; assert!(ticks < 120, "{who}") }
        let subs = s.sim().world.subs.clone();
        let lies: Vec<[usize; 3]> = s.rot().unwrap().patches.keys().copied().filter(|at| fv_rot::subs::is_flesh(&subs, s.sim().world.get(at[0], at[1], at[2]).substance) && !before.contains(at)).collect();
        assert!(lies.len() > 10, "{who}: {}", lies.len());
        let mut light = Vec::new();
        for _ in 0..6 {
            let v = s.valley_view().unwrap();
            // Its uppermost cells.
            let up: Vec<f32> = lies.iter().filter(|c| !lies.contains(&[c[0], c[1], c[2] + 1])).map(|c| {
                let [a, b, z] = [0, 1, 2].map(|k| c[k] - v.at[k] as usize);
                v.cells[(z * v.ny + b) * v.nx + a].light.iter().sum()
            }).collect();
            light.push(up.iter().sum::<f32>() / up.len() as f32);
            s.step(1);
        }
        eprintln!("{who}: {light:.0?} W/m², view by view");
        for l in &light { assert!(*l > 0.5 * light[5] && *l < 2.0 * light[5], "{who}: {light:?}") }
        before.extend(lies);
    }
}

/// Two people in the valley die one after the other before the ground is
/// ready: both deaths come (neither is lost), each lies in layers rather
/// than one flattened sheet, and the books stay exact.
#[cfg(feature = "rot")]
#[test]
fn two_deaths_in_the_valley_both_come_in_the_shape_of_a_body() {
    let mut s = Sandbox::generated(16, 7).unwrap();
    s.step(2);
    let (nx, ny, nz) = (s.sim().world.nx as i32, s.sim().world.ny as i32, s.sim().world.nz as i32);
    s.place_body(nx / 3, ny / 3, nz - 1, "person");
    s.place_body(2 * nx / 3, 2 * ny / 3, nz - 1, "person");
    for _ in 0..10 { s.step(1); check(&s, "standing") }
    assert!(s.body_dies(), "the second placed dies (or waits)");
    // `body_dies` takes the person placed last; after them, the other.
    let mut ticks = 0;
    while s.living_now().figures.len() > 1 { s.step(1); ticks += 1; check(&s, "first death"); assert!(ticks < 120) }
    assert!(s.body_dies(), "then the first placed");
    while !s.living_now().figures.is_empty() { s.step(1); ticks += 1; check(&s, "second death"); assert!(ticks < 240) }
    let cells: Vec<[usize; 3]> = s.rot().unwrap().patches.keys().copied().filter(|at| fv_rot::subs::is_tissue(&s.sim().world.subs, s.sim().world.get(at[0], at[1], at[2]).substance)).collect();
    for half in [cells.iter().filter(|c| (c[0] as i32) < nx / 2).collect::<Vec<_>>(), cells.iter().filter(|c| (c[0] as i32) >= nx / 2).collect()] {
        assert!(half.len() > 10, "each body is there: {} flesh cells", half.len());
        let (lo, hi) = (half.iter().map(|c| c[2]).min().unwrap(), half.iter().map(|c| c[2]).max().unwrap());
        assert!(hi > lo, "lies in layers, not one sheet: rows {lo}..={hi}");
    }
}

/// On the screen no one jumps from one act to the next: stopping, and coming down
/// dying, no joint leaps in a tick, and wherever the bare poses do it moves less.
#[cfg(feature = "rot")]
#[test]
fn no_one_jumps_on_the_screen() {
    let mut s = Sandbox::new("ground", 24, 24, 24, 3).unwrap();
    s.place_body(8, 12, 23, "person");
    let mut last: Option<[Vec<[f32; 3]>; 2]> = None;
    let (mut most, mut leaps) = ([0.0f32; 2], 0);
    for t in 0..70 {
        if t == 10 { assert!(s.walk_to(16, 12, false)) }
        if t == 30 { assert!(s.body_dies()) }
        s.step(1);
        let (bare, drawn) = (s.living_now(), s.living_drawn());
        if drawn.figures.is_empty() { break }
        let now = [bare, drawn].map(|l| l.figures[0].joints.clone());
        if let Some(l) = &last {
            let far = [0, 1].map(|k| now[k].iter().zip(&l[k]).map(|(a, b)| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt()).fold(0.0, f32::max));
            if far[0] > 2.0 { leaps += 1; assert!(far[1] < far[0] * 0.8, "tick {t}: {far:?}") }
            for k in 0..2 { most[k] = most[k].max(far[k]) }
        }
        last = Some(now);
    }
    eprintln!("the most a joint moves in a tick, cells: {:.2} bare, {:.2} on the screen", most[0], most[1]);
    assert!(most[1] < 3.0 && leaps >= 2, "{most:?}, {leaps} leaps");
}

/// A body dries from the moment it lies there, before anyone skips ahead: in
/// the box, and in the valley (on two levels).
#[cfg(feature = "rot")]
#[test]
fn a_body_dries_before_any_skip() {
    let boxed = Sandbox::new("ground", 24, 24, 24, 3).unwrap();
    let valley = Sandbox::generated_in(8, 3, 1000).unwrap();
    for (what, mut s, at) in [("box", boxed, (12, 12, 23)), ("valley", valley, (40, 40, 400))] {
        s.step(2);
        s.place_body(at.0, at.1, at.2, "person");
        s.step(20);
        assert!(s.body_dies(), "{what}");
        let flesh = |s: &Sandbox| {
            let w = &s.sim().world;
            w.brick_ids().flat_map(|b| &w.cells[b * 512..(b + 1) * 512]).filter(|c| w.subs[c.substance as usize].hide.present()).map(|c| c.water.0).sum::<i64>()
        };
        let mut ticks = 0;
        while flesh(&s) == 0 || !s.living_now().figures.is_empty() { s.step(1); ticks += 1; assert!(ticks < 400, "{what}: lies as flesh") }
        let wet = flesh(&s);
        s.step(10 * 20);
        let lost = wet - flesh(&s);
        check(&s, what);
        eprintln!("{what}: a body of {} kg of water lost {:.2} g in ten seconds", wet / 1_000_000_000, lost as f64 / 1e6);
        assert!(lost > 0, "{what}: it dries");
    }
}

/// Urine feeds the soil: a person's, let go before rot has started and after,
/// becomes ammonium where it went in, all of its nitrogen, once each, over some hours, with the
/// books exact.
#[cfg(feature = "rot")]
#[test]
fn a_persons_urine_feeds_the_soil_they_stand_on() {
    use fv_body::{body::Outcome, Act};
    let mut s = Sandbox::new("ground", 24, 24, 24, 3).unwrap();
    s.step(2);
    let id = s.place_body(8, 8, 23, "person");
    for _ in 0..40 { s.step(1); }
    const UREA: i64 = 3_000_000; // µg, in 300 g of water
    // Lets it go and returns where; the world is the sandbox's own.
    let go = |s: &mut Sandbox| {
        let mut bodies = std::mem::replace(s.bodies_mut().unwrap(), Default::default());
        let b = bodies.list.iter_mut().find(|b| b.id as u32 == id).unwrap();
        (b.thirst, b.frame, b.bladder, b.urea) = (b.thirst + 300_000_000, b.frame - 300_000_000, 300_000_000, UREA);
        let who = b.id;
        let out = bodies.act(who, Act::Relieve, s.sim_mut());
        assert_eq!(out, Some(Outcome::Relieved { mass: 300_000_000 }));
        let at: Vec<[usize; 3]> = bodies.wetted.iter().map(|w| w.at.map(|v| v as usize)).collect();
        *s.bodies_mut().unwrap() = bodies;
        at
    };
    let ammonium = |s: &Sandbox, at: &[[usize; 3]]| at.iter().map(|&c| s.rot().unwrap().soil_nitrogen(c).map_or(0, |v| v.0)).sum::<i64>();
    let whole = |s: &Sandbox, at: &[[usize; 3]]| at.iter().map(|&c| s.rot().unwrap().whole_urea(c)).sum::<i64>();
    let n = |s: &Sandbox, at: &[[usize; 3]]| ammonium(s, at) + whole(s, at);
    let of_urea = UREA * 1_000 / 2_144;
    let first = go(&mut s);
    for _ in 0..5 { s.step(1); check(&s, "before rot") }
    assert!(!s.bodies().unwrap().wetted.is_empty(), "it waits for rot to start");
    // The shortest skip, so next to none has turned to nitrate or gone.
    assert!(s.advance_rot(1.0));
    let hour = (ammonium(&s, &first), whole(&s, &first));
    assert!(hour.0 > 0 && hour.1 > 0, "part of it broken down, part still urea: {hour:?}");
    check(&s, "rot started");
    assert!(s.bodies().unwrap().wetted.is_empty(), "handed over, once");
    let had = n(&s, &first);
    assert!(had >= of_urea * 99 / 100, "{had} µg of nitrogen where {of_urea} went in");
    let again = go(&mut s);
    let before = n(&s, &again);
    s.step(1);
    check(&s, "after rot");
    assert!(s.bodies().unwrap().wetted.is_empty());
    let more = n(&s, &again) - before;
    assert!((more - of_urea).abs() < of_urea / 100, "{more} µg more, of {of_urea}");
    s.rot().unwrap().check(s.sim()).unwrap();
    // What rot can't take waits, and isn't lost: here, said to be in the air.
    s.bodies_mut().unwrap().wetted.push(fv_body::urine::Wetted { at: [1, 1, 20], water: 1_000, urea: 1_000 });
    for _ in 0..3 { s.step(1); }
    assert_eq!(s.bodies().unwrap().wetted.len(), 1);
    check(&s, "refused");
}

/// Blood in the soil rots as blood: a person's, lost before rot has started and
/// after, is soft matter where it went in, all of it, once each, with the books exact.
#[cfg(feature = "rot")]
#[test]
fn a_persons_blood_rots_as_blood() {
    let mut s = Sandbox::new("ground", 24, 24, 24, 3).unwrap();
    s.step(2);
    let id = s.place_body(8, 8, 23, "person");
    for _ in 0..40 { s.step(1); }
    // Loses 200 g and returns the soft matter in it, by cell.
    let bleed = |s: &mut Sandbox| -> Vec<([usize; 3], i64)> {
        let mut bodies = std::mem::take(s.bodies_mut().unwrap());
        assert_eq!(bodies.bleed(id as u64, 200_000_000, s.sim_mut()).unwrap().mass, 200_000_000);
        let to = bodies.bloodied.iter().map(|b| (b.at.map(|v| v as usize), b.volatile)).collect();
        *s.bodies_mut().unwrap() = bodies;
        to
    };
    let soft = |s: &Sandbox, to: &[([usize; 3], i64)]| to.iter().map(|(at, _)| s.rot().unwrap().patches.get(at).map_or(0, |p| p.pool[fv_rot::LIT_M] as i64)).sum::<i64>();
    let first = bleed(&mut s);
    let of = |to: &[([usize; 3], i64)]| to.iter().map(|t| t.1).sum::<i64>();
    assert!(of(&first) > 20_000_000, "{first:?}");
    for _ in 0..5 { s.step(1); check(&s, "before rot") }
    assert!(!s.bodies().unwrap().bloodied.is_empty(), "it waits for rot to start");
    assert!(s.advance_rot(1.0));
    check(&s, "rot started");
    assert!(s.bodies().unwrap().bloodied.is_empty(), "handed over, once");
    // (Soil has some soft matter of its own; what the first lost has gone in too.)
    let (had, all) = (soft(&s, &first), of(&first));
    assert!(had >= all * 99 / 100, "{had} µg soft where {all} went in");
    // The same again, now that rot knows the ground.
    let was: Vec<_> = first.iter().map(|(at, _)| (*at, soft(&s, &[(*at, 0)]))).collect();
    let again = bleed(&mut s);
    s.step(1);
    check(&s, "after rot");
    assert!(s.bodies().unwrap().bloodied.is_empty());
    let before: i64 = again.iter().map(|(at, _)| was.iter().find(|w| w.0 == *at).map_or(0, |w| w.1)).sum();
    let more = soft(&s, &again) - before;
    eprintln!("soft matter: {had} of {all}, then {more} of {}", of(&again));
    assert!((more - of(&again)).abs() < of(&again) / 50, "{more} µg more, of {}", of(&again));
    s.rot().unwrap().check(s.sim()).unwrap();
    // On stone nothing rots, and nothing is left waiting.
    s.bodies_mut().unwrap().bloodied.push(fv_body::bleed::Soaked { at: [1, 1, 20], volatile: 1_000, mass: 1_000 });
    s.step(1);
    assert!(s.bodies().unwrap().bloodied.is_empty());
    check(&s, "nowhere to rot");
}

/// The same when it is a death that starts rot: who bleeds and then dies leaves blood
/// in the ground that rots as blood.
#[cfg(feature = "rot")]
#[test]
fn blood_from_before_a_death_rots_as_blood() {
    let mut s = Sandbox::new("ground", 24, 24, 24, 3).unwrap();
    s.step(2);
    let id = s.place_body(8, 8, 23, "person");
    for _ in 0..40 { s.step(1); }
    let mut bodies = std::mem::take(s.bodies_mut().unwrap());
    bodies.bleed(id as u64, 200_000_000, s.sim_mut()).unwrap();
    let to: Vec<([usize; 3], i64)> = bodies.bloodied.iter().map(|b| (b.at.map(|v| v as usize), b.volatile)).collect();
    *s.bodies_mut().unwrap() = bodies;
    assert!(s.rot().is_none(), "nothing rots yet");
    assert!(s.body_dies());
    for _ in 0..600 { if s.rot().is_some() { break } s.step(1); }
    let r = s.rot().expect("a death starts rot");
    assert!(s.bodies().unwrap().bloodied.is_empty(), "handed over");
    let (mut had, mut all) = (0, 0);
    for (at, v) in &to { had += r.patches[at].pool[fv_rot::LIT_M] as i64; all += v; }
    eprintln!("soft matter: {had} of {all}");
    assert!(all > 20_000_000 && had >= all * 99 / 100, "{had} µg soft where {all} went in");
    r.check(s.sim()).unwrap();
    check(&s, "dead");
}

/// One body's warmth leaves the valley's coarse air as its plume would
/// (row 151): a man standing, a deer lying and a man walking 3 m legs to
/// and fro, in the 50 m and the 128 m valley, each for ten minutes, never
/// have the levels cover more than a few bricks of air round them. Before the cure (from 22 Dec) the
/// man's covered air grew past 500 bricks within a minute and to the whole
/// 50 m valley within three; the deer's past 700 within ten.
#[test]
fn a_still_man_or_deer_keeps_the_valleys_air_uncovered() {
    use fv_body::{Act, body::Build, wild::Posture};
    for metres in [50u32, 128] {
        for (man, walks) in [(true, false), (false, false), (true, true)] {
            let (mut sim, _) = fv_wasm::valley::build(metres, 1);
            for _ in 0..40 { sim.step() }
            let mut b = fv_body::Bodies::default();
            let (x, y) = if metres == 50 { (120i64, 150i64) } else { ((sim.world.nx / 2) as i64, (sim.world.ny / 2 - 10) as i64) };
            let z = (0..sim.world.nz as i64).rev().find(|&z| fv_body::ground::solid(&sim.world, [x, y, z])).unwrap();
            let id = b.place(x, y, z + 1, if man { Build::MAN } else { Build::DEER }, &sim.world);
            if !man { b.act(id, Act::Posture(Posture::Bedded), &mut sim); }
            let mut most = 0;
            let goals = [[(x + 30) * 100_000, y * 100_000], [(x - 30) * 100_000, (y + 10) * 100_000]];
            for t in 0..12_000 {
                // (A new leg every 5 s, at 1.2 m/s.)
                if walks && t % 100 == 0 { b.act(id, Act::WalkTo { goal: goals[(t / 100) as usize % 2], speed: 60_000 }, &mut sim); }
                sim.step();
                b.step(&mut sim);
                most = most.max(sim.levels.as_ref().unwrap().box_bricks());
                assert!(most <= 64, "{metres} m, {}: the levels cover {most} bricks of air at tick {t}", if walks { "a man walking" } else if man { "a man standing" } else { "a deer lying" });
            }
            assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "{metres} m: books");
        }
    }
}
