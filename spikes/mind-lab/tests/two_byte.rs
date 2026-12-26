//! A person's look is two bytes (`mind::KindIx`): a run may have up to `MAX_SLOTS` (500) person
//! slots. Slots 0-241 keep the kinds they had when a look was a byte (so every earlier pin holds:
//! `hashes`), kind 255 stays "none", and a run past 242 people builds, steps the same on any
//! number of threads, saves and loads, and says loudly when births were refused for want of a slot.
//! `cargo test --release --test two_byte -- --nocapture`
use fv_mind_lab::people::world::{kind_count, person_kind, Kind, NONE_KIND, PEOPLE};
use fv_mind_lab::wild::bridge::NO_KIND;
use fv_mind_lab::wild::harness::{births_blocked_line, live};
use fv_mind_lab::wild::save::{load, save};
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, MAX_SLOTS, OLD_SLOTS};

#[test]
fn kinds_below_the_old_cap_are_unchanged_and_none_is_skipped() {
    assert_eq!(NO_KIND as usize, NONE_KIND);
    // The one-byte rule, for every slot the old cap allowed (and one more, which reached 254).
    for j in 0..=OLD_SLOTS {
        let old = if j < PEOPLE { j } else { Kind::Fox as usize + 1 + j - PEOPLE };
        assert_eq!(person_kind(j) as usize, old, "slot {j}");
        assert!(old < 255);
    }
    assert_eq!(person_kind(OLD_SLOTS + 1), 256, "past 254 the next look skips 255");
    let ks: Vec<u16> = (0..MAX_SLOTS).map(person_kind).collect();
    assert!(ks.windows(2).all(|w| w[0] < w[1]), "every slot a look of its own");
    assert!(!ks.contains(&NO_KIND));
    // The tables: one entry a kind, unchanged in size below the old cap.
    for n in [5, 100, OLD_SLOTS, OLD_SLOTS + 1, OLD_SLOTS + 2, MAX_SLOTS] {
        let want = if Kind::Fox as usize + 1 + n - PEOPLE > 255 { Kind::Fox as usize + 2 + n - PEOPLE } else { Kind::Fox as usize + 1 + n - PEOPLE };
        assert_eq!(kind_count(n, true), want, "{n} people");
        assert!(kind_count(n, true) > person_kind(n - 1) as usize);
    }
    let p = fv_mind_lab::people::species::village_people_rh2(MAX_SLOTS, true, false, true);
    assert_eq!(p.species.kinds.len(), kind_count(MAX_SLOTS, true));
    assert_eq!(p.species.kinds[NONE_KIND].name, "none");
    assert_eq!(fv_mind_lab::people::species::village_people_rh2(OLD_SLOTS, true, false, true).species.kinds.len(), 254);
}

fn alive(s: &Sim) -> usize { s.w.bodies.iter().filter(|b| b.alive).count() }

#[test]
fn a_run_past_242_people() {
    let mode = expand_mode("T3-base13+p40+cap500");
    let spec = Spec::new(&mode, 3, 30);
    let mut a = Sim::build(&spec);
    assert_eq!(a.folk.len(), 500);
    let n0 = alive(&a);
    println!("founded {n0} people in {} slots", a.folk.len());
    assert!(n0 > OLD_SLOTS, "more people than the old cap: {n0}");
    // Every living person's look (in every mind's kinds) is its own, none is 255.
    let m = &a.folk[0].p.m;
    assert_eq!(m.kinds.len(), kind_count(500, true));
    let mut b = Sim::build(&spec);
    let order: Vec<usize> = (0..a.folk.len()).collect();
    let rev: Vec<usize> = order.iter().rev().copied().collect();
    for _ in 0..40 { a.step(1, &order); b.step(3, &rev); }
    assert_eq!(a.state_hash(), b.state_hash(), "threads and order don't matter past 242");
    // A save past 242 loads and goes on the same.
    let bytes = save(&mut a, &[]);
    let mut c = load(&bytes).expect("loads").sim;
    assert_eq!(c.state_hash(), a.state_hash());
    for _ in 0..20 { a.step(2, &order); c.step(2, &order); }
    assert_eq!(c.state_hash(), a.state_hash());
    assert!(alive(&a) > OLD_SLOTS);
    // The old cap's modes refuse no more than they did: the cap is the mode's.
    assert_eq!(Sim::build(&Spec::new(&expand_mode("T3-base13"), 3, 30)).folk.len(), OLD_SLOTS);
}

#[test]
fn births_refused_are_said_loudly() {
    let mut s = Sim::build(&Spec::new(&expand_mode("T3-base13"), 3, 30));
    assert_eq!(births_blocked_line(&s), None);
    assert_eq!(live(&s).births_blocked, 0);
    s.w.ext3.blocked = 7;
    let t = births_blocked_line(&s).expect("a line");
    assert!(t.starts_with("!!! BIRTHS BLOCKED: 7 births refused") && t.contains("242 slots"), "{t}");
    assert_eq!(live(&s).births_blocked, 7);
}

#[test]
#[should_panic(expected = "at most 500 person slots")]
fn more_than_500_slots_is_refused() { Sim::build(&Spec::new(&expand_mode("T3-base13+cap501"), 3, 30)); }
