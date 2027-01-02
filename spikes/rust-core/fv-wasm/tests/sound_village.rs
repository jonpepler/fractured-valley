//! No fake sounds: a village lives for a few minutes in the valley, its people's
//! minds choosing what they say, and every creature's sound is checked against
//! what that creature did. Then they are gone, and only the land is heard.
#![cfg(all(feature = "sound", feature = "bodies"))]

use fv_body::body::{Body, Build, Mode};
use fv_body::units::*;
use fv_body::Act as Does;
use fv_mind_lab::wild::sim::{expand_mode, Sim as Minds, Spec, GAME_ARM};
use fv_mind_lab::wild::world::TICK as MIND_S;
use fv_sound::{minds, Act, ByHand};
use fv_wasm::sandbox::Sandbox;
use std::collections::BTreeMap;

/// How long the village lives here: so many ticks of its minds, and the first so
/// many seconds of each (they are four minutes long).
const MIND_TICKS: u64 = 2;
const SECONDS: u64 = 75;

#[test]
fn a_village_makes_only_the_sounds_of_what_it_does() {
    // mind-lab's village of six, until one of them says something with two or
    // more others near, and two of them then walk off somewhere.
    let mut m = Minds::build(&Spec::new(&expand_mode(&format!("{GAME_ARM}+small+v1+p6+w0")), 1, 60));
    let order: Vec<usize> = (0..m.folk.len()).collect();
    let places = |m: &Minds| m.w.bodies.iter().map(|b| [b.x, b.y]).collect::<Vec<_>>();
    let near = |a: [i32; 2], b: [i32; 2]| (0..2).all(|k| (a[k] - b[k]).abs() <= 7);
    let walks = |m: &Minds, i: usize| m.w.bodies[i].alive && m.w.age(i) >= 2 * 365;
    let (was, her) = loop {
        let was = places(&m);
        m.step(1, &order);
        assert!(m.w.t < 60 * 86_400, "nobody ever talks in company");
        let now = places(&m);
        let found = minds::said(&m.w).iter().map(|u| u.by).find(|&by| walks(&m, by) && {
            let here: Vec<usize> = (0..was.len().min(6)).filter(|&i| walks(&m, i) && near(was[i], was[by])).collect();
            here.len() >= 3 && here.iter().filter(|&&i| was[i] != now[i]).count() >= 2
        });
        if let Some(by) = found { break (was.clone(), was[by]) }
    };
    assert_eq!(MIND_S, 240);

    let mut s = Sandbox::generated(16, 7).unwrap();
    let size = s.size();
    let mid = [size[0] as i64 / 2, size[1] as i64 / 2];
    s.set_wind(2_000, 500);
    s.sound_on(true);
    let z = s.ground(mid[0] as i32, mid[1] as i32);
    s.sound_listener(mid[0] as i32, mid[1] as i32, z + 16);

    // Whoever was within 7 m of the speaker gets a body, a metre there a metre
    // here; and who walks off is followed as far as this land goes.
    let here = |at: [i32; 2]| [0, 1].map(|k| mid[k] + ((at[k] - her[k]) as i64 * 10).clamp(-70, 70));
    let mut ids: BTreeMap<usize, u64> = BTreeMap::new();
    for i in 0..was.len().min(6) {
        // (Babes in arms have no body of their own yet.)
        if !walks(&m, i) || !near(was[i], her) { continue }
        let (age, at) = (m.w.age(i) / 365, here(was[i]));
        let build = Build::villager(m.w.ext3.female[i], age.min(90) as u8);
        if ids.is_empty() { s.place_body(at[0] as i32, at[1] as i32, size[2] as i32 - 1, "person"); s.bodies_mut().unwrap().list.clear() }
        let w = s.sim().world.clone();
        ids.insert(i, s.bodies_mut().unwrap().place(at[0], at[1], size[2] as i64 - 1, build, &w));
    }
    eprintln!("{} of the six are here", ids.len());
    assert!(ids.len() >= 3);
    s.step(60);
    let t0 = std::time::Instant::now();

    let mut tally: BTreeMap<String, u32> = BTreeMap::new();
    // What minds chose to say: whose body, from which tick on.
    let mut chosen: Vec<(u64, u64, bool)> = Vec::new();
    let mut before: Vec<Body> = s.bodies().unwrap().list.clone();
    for n in 0..MIND_TICKS {
        // (The first is the one that was found.)
        if n > 0 { m.step(1, &order) }
        // They go where their minds have them, and say what their minds chose.
        for (&i, &id) in &ids {
            let to = here([m.w.bodies[i].x, m.w.bodies[i].y]);
            let b = s.bodies().unwrap().list.iter().find(|b| b.id == id).unwrap();
            if (0..2).any(|a| (b.pos[a] / CELL - to[a]).abs() > 5) {
                let mut all = s.bodies_mut().unwrap().clone();
                all.act(id, Does::WalkTo { goal: [to[0] * CELL + CELL / 2, to[1] * CELL + CELL / 2], speed: mm_s(1_300) }, s.sim_mut());
                *s.bodies_mut().unwrap() = all;
            }
        }
        let tick = s.sim().world.tick;
        let mut said = minds::utterances(&m, tick, |i| ids.get(&i).copied(), |_| 0);
        for t in 0..SECONDS * 20 {
            // One after another, three seconds apart.
            if t % 60 == 20 { if let Some(u) = said.pop() {
                let (id, cry) = (u.who, u.what.intent == fv_speech::Intent::CallForHelp);
                eprintln!("{id} {} to {:?}: {:?}", u.what.plain(), u.to, u.how);
                if s.say(u) { chosen.push((id, s.sim().world.tick, cry)) }
            } }
            s.step(1);
            let now = s.bodies().unwrap().list.clone();
            for e in s.sound_events() {
                let Some(c) = e.cause else { assert!((e.kind as u8) < 10, "a creature's sound without a cause: {e:?}"); continue };
                assert_eq!(c.tick, s.sim().world.tick, "{c:?}");
                let b = now.iter().find(|b| b.id == c.who).expect("nobody by that name");
                let was = before.iter().find(|b| b.id == c.who).unwrap();
                match c.act {
                    Act::Lands(k) => assert_ne!(b.foot(k as usize), was.foot(k as usize), "{c:?}: that foot didn't come down"),
                    Act::Slaps(k) | Act::Presses(k) => assert!(b.foot(k as usize).is_some()),
                    Act::Brushes => assert_ne!(b.pos, was.pos),
                    // It breathes for what it burns: it is alive and burning.
                    Act::Breathes => assert!(b.store < was.store || b.stomach < was.stomach, "{c:?}: it burnt nothing"),
                    Act::Speaks | Act::CriesOut => assert!(chosen.iter().any(|(who, from, cry)| *who == c.who && c.tick > *from && c.tick <= from + 100 && *cry == (c.act == Act::CriesOut)), "{c:?}: no mind chose that"),
                    Act::ComesDown => assert!(matches!(was.mode, Mode::Fall { .. }) && !matches!(b.mode, Mode::Fall { .. })),
                    Act::Bites | Act::Chews => assert!(matches!(b.mode, Mode::Eat(_))),
                    Act::ByHand(ByHand::Cough | ByHand::Sneeze | ByHand::Snore) => panic!("nobody has a cause for {c:?}"),
                    a => panic!("nobody did {a:?}"),
                }
                *tally.entry(format!("{:?}", c.act)).or_insert(0) += 1;
            }
            before = now;
        }
    }
    eprintln!("(took {:.0} s)", t0.elapsed().as_secs_f64());
    eprintln!("{} s, {} things said: {tally:?}", MIND_TICKS * SECONDS, chosen.len());
    for a in ["Lands(0)", "Lands(2)", "Breathes", "Speaks"] { assert!(tally.contains_key(a), "never {a}") }

    // Everyone is gone: the wind in the grass, and nothing of anybody's.
    s.bodies_mut().unwrap().list.clear();
    let mut wind = 0;
    for _ in 0..200 {
        s.step(1);
        for e in s.sound_events() { assert!(e.cause.is_none() && (e.kind as u8) < 10, "a sound of nobody's: {e:?}"); wind += 1 }
    }
    assert!(wind > 0, "the wind has stopped too");
}
