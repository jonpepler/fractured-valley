//! Lead note 6nrq (`touchfelt`, the company gap): relief counted only people seen while awake, so
//! the warmth of someone lying against a sleeper was never learnt. With `touchfelt` a sleeper's feed
//! carries the bodies within 1 m (`Feed::touch`), and when cold eases in sleep relief credits them,
//! through the ordinary route (the need's link to the person, and the person's to what it wants),
//! learnt on leaving the stay. No rule says where to lie.
use fv_mind_lab::store::Store as _;
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM_29DEC as GAME_ARM};

fn mode(parts: &str) -> String { expand_mode(&format!("{GAME_ARM}{parts}")) }

#[test]
fn off_by_default_and_on_only_with_the_part() {
    let off = Sim::build(&Spec::new(&mode(""), 1, 1));
    let on = Sim::build(&Spec::new(&mode("+touchfelt"), 1, 1));
    assert!(!off.w.sw.touch && on.w.sw.touch);
    assert_ne!(off.state_hash(), on.state_hash());
}

/// Over every villager after 8 days: (links from cold to a person with weight, their weight).
fn cold_to_people(parts: &str) -> (i64, i64) {
    let mut s = Sim::build(&Spec::new(&mode(parts), 1, 8));
    s.run_days(8, 1);
    let (mut n, mut w) = (0, 0);
    for v in &s.folk {
        for &p in v.p.pnode.iter().filter(|&&p| p != u32::MAX) {
            if let Some(k) = v.p.m.store.find(v.p.ids.cold, p, fv_mind_lab::graph::lt::FEELS) { let x = v.p.m.store.slow(k) as i64; if x > 0 { n += 1; w += x; } }
        }
    }
    (n, w)
}

#[test]
fn a_neighbour_felt_in_sleep_is_learnt_as_easing_cold() {
    // (Made before `plants4` (lead note uxhv) and held there. With it, on 31 Dec, touch gave 6 000
    // links weighing 855 608 against 6 073 and 909 663: to be looked at before `touchfelt` is on.)
    // (Held on the 29 Dec arm too: with `nightmind`, on 1 Jan, touch gave 6 141 links weighing
    // 908 265 against 6 141 and 920 625, as little as with `plants4`: the same look first.)
    let (n0, w0) = cold_to_people("+noplants4");
    let (n1, w1) = cold_to_people("+touchfelt+noplants4");
    // (Seed 1, 8 days: 6 192 links weighing 1 015 533 against 6 049 and 976 013.)
    assert!(n1 > n0 && w1 > w0, "with touch {n1} links, {w1}; without {n0}, {w0}");
}
