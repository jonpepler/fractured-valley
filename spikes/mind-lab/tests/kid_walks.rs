//! The lead's rule (24 Dec 2026): a 6- or 7-year-old's daily walk is bounded, under
//! `DAY_LIMIT_M` a day.
//!
//! Known gap (`spikes/rust-core/fv-soak/known-gaps/mind-lab.tsv`): today a lean 6–7 with its
//! larder bare and no food near home ping-pongs. `range9` sends it to the nearest food plant on
//! its land within `OLDER_RANGE` of the hut, about 4 km out, its keeper following only from within
//! 1 km (`World::bring_to_food`); fed past half, `range2` walks it back towards the nearest adult
//! (`World::keep_close2`); starving again, it goes back out, and never sleeps. The store's
//! `research/mind-lab/stock2b-kids-trace.md` traced it in long runs (s4 uid 112, days 486–502,
//! 48–62 km a day). The fix (`feed2`) is to come; until then the test is expected to fail, with
//! the message below.
//!
//! The scenario sets that day up directly instead of replaying two years: trial arm T3-base13t,
//! seed 4, after day 1. One 6–7 of a village is made lean (`LEAN_FAT_J`), the village's larder
//! is held bare and the food plants within `BARE_M` of its hut are held picked clean, so the
//! nearest food is out past the child's range. Then `DAYS` days, every living 6–7's walk measured
//! tick by tick. Today (24 Dec 2026) the lean child (uid 42; the nearest food 3.4 km from its hut)
//! walks 7, 5, 29, 7 and 50 km on days 1–5.
//! `cargo test --release --test kid_walks -- --nocapture`

use fv_mind_lab::wild::fixed::dist;
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec};
use fv_mind_lab::wild::world::{What, DAY_S, FED_CAP, OLDER_RANGE, TICK};

/// The lead's bound on a 6–7's day (m).
const DAY_LIMIT_M: i64 = 15_000;
/// Food plants within this of the lean child's hut are held picked clean (m).
const BARE_M: i64 = 3_000;
const DAYS: u32 = 5;
/// The lean child's reserves (J): with its short-term store a quarter full, under `KID_HUNGRY_H`
/// hours at rest, so `range9` counts it as starving, as the traced children were.
const LEAN_FAT_J: i64 = 8_000_000;
const SIX: i32 = 6 * 365;
const EIGHT: i32 = 8 * 365;

#[test]
#[should_panic(expected = "a 6-7-year-old walked over 15 km in a day")]
fn a_six_or_seven_year_old_walks_under_15_km_a_day() {
    // (Made on the world before `plants4` (lead note uxhv), and held there: with four times the
    // stock at each plant place the child out past its range is fed before it runs dry, so the
    // made day no longer shows the back and forth (31 Dec: at most 12.1 km a day, the lean child
    // 10.1 km), but `range9` and `range2` still make it.)
    let mut s = Sim::build(&Spec::new(&expand_mode("T3-base13t+noplants4"), 4, 1 + DAYS));
    s.run_days(1, 1);
    let w = &s.w;
    // The lean child: the first 6–7 whose village has a food plant with food on it between
    // `BARE_M` and `OLDER_RANGE` of its hut, on the child's own piece of land.
    let food_out = |i: usize| {
        let (hut, _) = w.huts[w.bodies[i].village as usize];
        let (hx, hy) = (w.places[hut].x, w.places[hut].y);
        let mine = w.land.get(w.terrain.patch_of(w.bodies[i].x, w.bodies[i].y)).copied();
        (0..w.made0).filter(|&k| { let q = &w.places[k]; matches!(q.what, What::Plant(_)) && q.on && q.amount > 0 && w.land.get(w.terrain.patch_of(q.x, q.y)).copied() == mine })
            .map(|k| dist((w.places[k].x - hx) as i64, (w.places[k].y - hy) as i64)).filter(|&d| d > BARE_M && d <= OLDER_RANGE.0).min()
    };
    let lean = (0..w.bodies.len()).find(|&i| w.bodies[i].alive && !w.bodies[i].wanderer && (SIX..EIGHT).contains(&w.age(i)) && food_out(i).is_some())
        .expect("a 6-7 whose village has food out past 3 km");
    let v = s.w.bodies[lean].village as usize;
    let (hut, _) = s.w.huts[v];
    let (hx, hy) = (s.w.places[hut].x, s.w.places[hut].y);
    println!("lean child: slot {lean}, uid {}, age {} days, village {v}; nearest food {} m from its hut", s.w.ext3.uid[lean], s.w.age(lean), food_out(lean).unwrap());
    {
        let b = &mut s.w.bodies[lean];
        b.fat = LEAN_FAT_J;
        b.fed = FED_CAP / 4;
    }
    let hold_bare = |s: &mut Sim| {
        let w = &mut s.w;
        for k in 0..w.places.len() {
            let q = &mut w.places[k];
            let near = dist((q.x - hx) as i64, (q.y - hy) as i64) <= BARE_M;
            if q.what == What::Larder(v as u8) || (k < w.made0 && matches!(q.what, What::Plant(_)) && near) { q.amount = 0; }
        }
    };
    let order: Vec<usize> = (0..s.folk.len()).collect();
    let mut worst: Vec<(u32, u32, i32, i64)> = vec![];
    for _ in 0..DAYS {
        let day = s.day();
        let n = s.w.bodies.len();
        let mut walked = vec![0i64; n];
        let mut at: Vec<(i32, i32)> = s.w.bodies.iter().map(|b| (b.x, b.y)).collect();
        for _ in 0..DAY_S / TICK {
            hold_bare(&mut s);
            s.step(1, &order);
            for i in 0..n {
                let b = &s.w.bodies[i];
                walked[i] += dist((b.x - at[i].0) as i64, (b.y - at[i].1) as i64);
                at[i] = (b.x, b.y);
            }
        }
        let kids: Vec<usize> = (0..n).filter(|&i| s.w.bodies[i].alive && !s.w.bodies[i].wanderer && (SIX..EIGHT).contains(&s.w.age(i))).collect();
        let &top = kids.iter().max_by_key(|&&i| (walked[i], std::cmp::Reverse(i))).expect("6-7s alive");
        println!("day {day}: {} 6-7s; the most walked: uid {} {} m (the lean child {} m)", kids.len(), s.w.ext3.uid[top], walked[top], walked[lean]);
        worst.extend(kids.iter().filter(|&&i| walked[i] >= DAY_LIMIT_M).map(|&i| (day, s.w.ext3.uid[i], s.w.age(i), walked[i])));
    }
    assert!(worst.is_empty(), "a 6-7-year-old walked over 15 km in a day (day, uid, age in days, m): {worst:?}");
}
