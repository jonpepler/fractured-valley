//! What happened to me (`Config::memo`, step 1: the memories and the rule, nothing reading them),
//! on the fox-mind: the rule, fading, cues, forgetting, a place node taken over, and its save.

use fv_mind_lab::fox::sim::Sim;
use fv_mind_lab::long::ck::Cx;
use fv_mind_lab::memo::{act, faded, memo_ck, Memo, MemoCfg, Priors, CUE_GROWN, CUE_NOTICED, NO_CUE, NO_KIND, NO_PLACE};
use fv_mind_lab::rng::hash;
use std::sync::Arc;

const C: MemoCfg = MemoCfg { alpha: 300, places: 6, kinds: 3, s_rows: 5, fade_d_s: 1_000, fade_s_s: 2_000, alpha_unharmed: None, kind_fades_to_prior: false };
const DAY: u32 = 86_400;

fn sim() -> Sim {
    let mut s = Sim::new(5);
    s.m.cfg.memo = Some(C);
    s.m.temperament.reactivity = 500;
    s
}
/// A learnt place node, any.
fn place(s: &Sim) -> u32 { s.m.place_nodes[0] }

#[test]
fn one_harm_moves_danger_a_share_toward_it_and_it_fades() {
    let mut s = sim();
    let pn = place(&s);
    s.m.memo_harm(pn, 1, 1000, 100);
    assert_eq!(s.m.memo_d_place(pn, 100), 300, "α of the way from 0");
    assert_eq!(s.m.memo_d_kind(1, 100), 300);
    // (Half left after τ: the temperament at 500 leaves τ as set.)
    assert_eq!(s.m.memo_d_place(pn, 100 + C.fade_d_s), 150);
    // A second harm, later, from what is left: 150 + 0.3 × 850.
    s.m.memo_harm(pn, NO_KIND, 1000, 100 + C.fade_d_s);
    assert_eq!(s.m.memo_d_place(pn, 100 + C.fade_d_s), 405);
    // A harmless visit is a result of 0: extinction, by the same rule.
    s.m.memo_harm(pn, NO_KIND, 0, 100 + C.fade_d_s);
    assert_eq!(s.m.memo_d_place(pn, 100 + C.fade_d_s), 284, "405 − 0.3 × 405, in integers");
    // The reactive fade more slowly.
    let mut r = sim(); r.m.temperament.reactivity = 1000; r.m.memo_harm(pn, NO_KIND, 1000, 0);
    let mut c = sim(); c.m.temperament.reactivity = 0; c.m.memo_harm(pn, NO_KIND, 1000, 0);
    assert!(r.m.memo_d_place(pn, 2_000) > c.m.memo_d_place(pn, 2_000));
}

#[test]
fn reading_writes_nothing_so_looking_often_forgets_no_faster() {
    let mut a = sim();
    let pn = place(&a);
    a.m.memo_harm(pn, 2, 900, 0);
    a.m.memo_act(act::EAT, pn, NO_KIND, NO_CUE, false, 0);
    let b = a.m.memo.clone();
    for t in (0..5_000).step_by(7) { a.m.memo_d_place(pn, t); a.m.memo_d_kind(2, t); a.m.memo_s(act::EAT, pn, NO_KIND, NO_CUE, t); }
    assert_eq!(a.m.memo, b, "reads left the memory as it was");
    // (And the formula, faded in two steps, would end lower than in one.)
    let one = faded(1000, 0, 2_000, 1_000);
    let two = faded(faded(1000, 0, 1_000, 1_000), 0, 1_000, 1_000);
    assert!(two < one, "{two} {one}");
}

#[test]
fn an_act_that_fails_falls_from_its_prior_and_creeps_back() {
    let mut s = sim();
    let pn = place(&s);
    assert_eq!(s.m.memo_s(act::LIGHT, pn, NO_KIND, NO_CUE, 0), 500);
    for _ in 0..3 { s.m.memo_act(act::LIGHT, pn, NO_KIND, NO_CUE, false, 3); }
    let low = s.m.memo_s(act::LIGHT, pn, NO_KIND, NO_CUE, 3);
    assert_eq!(low, 172, "500 × 0.7³, in integers");
    assert!(s.m.memo_s(act::LIGHT, pn, NO_KIND, NO_CUE, 3 + 10 * C.fade_s_s) > 450, "back toward the prior with time");
    // (Another act at the place, or the act at another place, knows nothing of it.)
    assert_eq!(s.m.memo_s(act::EAT, pn, NO_KIND, NO_CUE, 3), 500);
    assert_eq!(s.m.memo_s(act::LIGHT, s.m.place_nodes[1], NO_KIND, NO_CUE, 3), 500);
}

/// WO34's need: a fox that misses grown hares that had seen it isn't put off leverets.
#[test]
fn misses_at_grown_prey_leave_the_young_at_their_prior() {
    let mut s = sim();
    let hare = 1;
    s.m.memo_priors = Arc::new(Priors { d0: vec![], s0: vec![((hare, 20), 400)] });
    let grown = CUE_GROWN | CUE_NOTICED;
    for t in 0..3 { s.m.memo_act(20, NO_PLACE, hare, grown, false, t); }
    assert!(s.m.memo_s(20, NO_PLACE, hare, grown, 3) < 200);
    assert_eq!(s.m.memo_s(20, NO_PLACE, hare, 0, 3), 400, "a leveret that hadn't noticed: the prior");
    assert_eq!(s.m.memo_s(20, NO_PLACE, hare, NO_CUE, 3), 400, "no row without a cue was written");
    s.m.memo_act(20, NO_PLACE, hare, NO_CUE, true, 4);
    assert_eq!(s.m.memo_s(20, NO_PLACE, hare, NO_CUE, 4), 580, "a result without a cue writes its own row");
    assert_eq!(s.m.memo_s(20, NO_PLACE, hare, 0, 4), 400);
}

/// The species' prior danger of a kind is read only where no row is kept, so it counts once.
#[test]
fn a_kinds_inborn_danger_is_where_learning_starts() {
    let mut s = sim();
    s.m.memo_priors = Arc::new(Priors { d0: vec![(2, 150)], s0: vec![] });
    assert_eq!(s.m.memo_d_kind(2, 0), 150);
    s.m.memo_harm(NO_PLACE, 2, 1000, 0);
    assert_eq!(s.m.memo_d_kind(2, 0), 405, "150 + 0.3 × 850");
}

#[test]
fn a_full_table_forgets_the_least_danger_and_the_least_sure_act() {
    let mut s = sim();
    let ps = s.m.place_nodes.clone();
    assert!(ps.len() > C.places as usize);
    // One near-fatal attack (one result) and trifles met ten times: the trifles go first.
    s.m.memo_harm(ps[0], NO_KIND, 1000, 0);
    for k in 1..C.places as usize { for t in 0..10 { s.m.memo_harm(ps[k], NO_KIND, 50, t); } }
    s.m.memo_harm(ps[C.places as usize], NO_KIND, 500, 10);
    assert_eq!(s.m.memo.d_place.len(), C.places as usize);
    assert!(s.m.memo_d_place(ps[0], 10) > 0, "the near-fatal attack is kept");
    // Acts: the one with fewest results goes.
    for k in 0..C.s_rows as usize { for t in 0..=k as u32 { s.m.memo_act(act::EAT, ps[k], NO_KIND, NO_CUE, true, t); } }
    s.m.memo_act(act::DRINK, ps[0], NO_KIND, NO_CUE, true, 9);
    assert_eq!(s.m.memo.s.len(), C.s_rows as usize);
    assert!(!s.m.memo.s.iter().any(|r| r.act == act::EAT && r.place == ps[0]), "the least sure went");
}

/// Danger at A; A forgotten; B learnt on A's node: B has no danger.
#[test]
fn a_place_learnt_on_a_forgotten_ones_node_has_none_of_its_danger() {
    let mut s = sim();
    let mut learnt = vec![];
    for k in 0..40 { if let Some(pi) = s.m.learn_place(10 + 7 * k, 10 + 3 * k) { learnt.push(pi); } }
    let n0 = s.m.place_nodes.len() - s.m.spare_places;
    let spare: Vec<usize> = (n0..s.m.place_nodes.len()).collect();
    assert!(spare.iter().all(|&pi| s.m.place_learnt(pi)), "every spare node holds a place");
    for &pi in &spare { let pn = s.m.place_nodes[pi]; s.m.memo_harm(pn, NO_KIND, 1000, 0); s.m.memo_act(act::EAT, pn, NO_KIND, NO_CUE, false, 0); }
    let before = s.m.memo.d_place.len();
    let b = s.m.learn_place(400, 400).expect("a node taken over");
    let pn = s.m.place_nodes[b];
    assert_eq!(s.m.memo_d_place(pn, 0), 0, "B carries nothing of A's danger");
    assert_eq!(s.m.memo_s(act::EAT, pn, NO_KIND, NO_CUE, 0), 500, "nor of how eating went there");
    assert_eq!(s.m.memo.d_place.len(), before - 1);
}

fn bytes(s: &mut Sim, now: u32) -> Vec<u8> { let mut c = Cx::writer(); memo_ck(&mut s.m, &mut c, now); c.buf }
fn read(b: &[u8], now: u32) -> Option<Memo> { let mut s = sim(); let mut c = Cx::reader(b.to_vec()); memo_ck(&mut s.m, &mut c, now); (!c.bad() && c.at_end()).then_some(s.m.memo) }
fn full(now: u32) -> Sim {
    let mut s = sim();
    let ps = s.m.place_nodes.clone();
    for k in 0..C.places as usize { s.m.memo_harm(ps[k % ps.len()], (k % C.kinds as usize) as u16, 100 * k as i32, now - k as u32); }
    for k in 0..C.s_rows as usize { s.m.memo_act(k as u8, ps[0], NO_KIND, NO_CUE, k % 2 == 0, now); }
    s
}

/// The memory goes through a save unchanged; cut, changed or random bytes are refused or read as
/// something a mind could hold, never a panic.
#[test]
fn a_saved_memory_comes_back_and_damaged_ones_do_no_harm() {
    let now = 10 * DAY;
    let mut s = full(now);
    let b = bytes(&mut s, now);
    assert_eq!(read(&b, now).as_ref(), Some(&s.m.memo));
    for cut in 0..b.len() { assert!(read(&b[..cut], now).is_none(), "cut at {cut}"); }
    assert!(read(&b, now - 10).is_none(), "a row later than the save");
    let mut opened = 0;
    let nk = s.m.kinds.len();
    for k in 0..200_000u64 {
        let r = |i: u64| hash(k, i, 5, 0x3e30);
        let mut x = b.clone();
        if k % 4 == 0 { x = (0..r(0) % 80).map(|i| r(i + 9) as u8 >> (r(1) % 8)).collect(); }
        else { for i in 0..1 + r(2) % 4 { let n = x.len() as u64; x[(r(i + 3) % n) as usize] = r(i + 7) as u8; } }
        let Some(m) = read(&x, now) else { continue };
        opened += 1;
        assert!(m.d_place.len() <= C.places as usize && m.d_kind.len() <= C.kinds as usize && m.s.len() <= C.s_rows as usize);
        assert!(m.d_place.iter().chain(&m.d_kind).all(|r| (0..=1000).contains(&r.v) && r.at <= now));
        assert!(m.d_kind.iter().all(|r| (r.key as usize) < nk));
        // (And a mind that read it can answer.)
        let mut t = sim(); t.m.memo = m.clone();
        for r in &m.s { t.m.memo_s(r.act, r.place, r.kind, r.cue, now); }
        for r in &m.d_place { t.m.memo_d_place(r.key, now); }
    }
    println!("{opened} of 200,000 damaged records opened");
    assert!(opened > 500);
    // (Refused, each for its reason.)
    let mut t = full(now); t.m.memo.d_place.push(t.m.memo.d_place[0]);
    let mut over = Cx::writer(); t.m.cfg.memo = Some(MemoCfg { places: 7, ..C }); memo_ck(&mut t.m, &mut over, now);
    assert!(read(&over.buf, now).is_none(), "more rows than the cap");
    let mut t = full(now); t.m.memo.d_place[1].key = t.m.memo.d_place[0].key;
    assert!(read(&bytes(&mut t, now), now).is_none(), "a key twice");
    let mut t = full(now); t.m.memo.d_kind[0].key = nk as u32;
    assert!(read(&bytes(&mut t, now), now).is_none(), "a kind it doesn't have");
    let mut t = full(now); t.m.memo.d_place[0].key = 999_999;
    assert!(read(&bytes(&mut t, now), now).is_none(), "a place it doesn't have");
    let mut t = full(now); t.m.memo.s[0].cue = 9;
    assert!(read(&bytes(&mut t, now), now).is_none(), "an unknown cue");
    let mut t = full(now); t.m.memo.s[0].v = 1001;
    assert!(read(&bytes(&mut t, now), now).is_none(), "a value past 1000");
    let mut t = full(now); t.m.memo.s[0].kind = 0;
    assert!(read(&bytes(&mut t, now), now).is_none(), "a row with a place and a kind");
    let mut z = sim(); z.m.cfg.memo = Some(MemoCfg { fade_d_s: 0, ..C });
    let mut c = Cx::reader(b.clone()); memo_ck(&mut z.m, &mut c, now);
    assert!(c.bad(), "a memory that fades in no time");
}

/// Off, nothing of it is hashed: every pinned hash stands.
#[test]
fn off_it_changes_no_hash() {
    use std::hash::{Hash, Hasher};
    let h = |s: &Sim| { let mut h = std::collections::hash_map::DefaultHasher::new(); s.m.hash(&mut h); h.finish() };
    let mut a = Sim::new(5);
    let b = Sim::new(5);
    a.m.memo.d_kind.push(fv_mind_lab::memo::DRow { key: 1, v: 500, n: 1, at: 0 });
    assert_eq!(h(&a), h(&b), "off, the memory isn't hashed");
    a.m.cfg.memo = Some(C);
    assert_ne!(h(&a), h(&b));
}

/// `alpha_unharmed` and `kind_fades_to_prior`, each alone: quiet meetings wear a born wariness down slowly, and a quiet year brings it back, by the
/// same target read or written; without them it is as it was.
#[test]
fn quiet_meetings_wear_wariness_down_and_it_comes_back() {
    let with = |a: Option<i16>, back: bool| {
        let mut s = sim();
        s.m.cfg.memo = Some(MemoCfg { alpha_unharmed: a, kind_fades_to_prior: back, ..C });
        s.m.memo_priors = std::sync::Arc::new(Priors { d0: vec![(2, 800)], s0: vec![] });
        s
    };
    let mut s = with(None, false);
    for _ in 0..30 { s.m.memo_unharmed(2, 0); }
    assert!(s.m.memo.d_kind.is_empty() && s.m.memo_d_kind(2, 0) == 800, "not counted");
    let mut s = with(Some(20), true);
    for _ in 0..30 { s.m.memo_unharmed(2, 0); }
    let worn = s.m.memo_d_kind(2, 0);
    assert!((380..480).contains(&worn), "{worn}");
    let later = s.m.memo_d_kind(2, 1_000_000);
    assert!((780..=800).contains(&later), "comes back to what it was born with: {later}");
    // (A write at that time starts from what a read says.)
    s.m.memo_unharmed(2, 1_000_000);
    assert_eq!(s.m.memo_d_kind(2, 1_000_000), (later as i64 + 20 * (0 - later as i64) / 1000) as i32);
    let mut s = with(Some(20), false);
    s.m.memo_unharmed(2, 0);
    assert!(s.m.memo_d_kind(2, 1_000_000) < 20, "without it, to nothing");
}
