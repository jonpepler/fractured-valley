//! Differential fuzzing for the lossless memory work (R4 stages 1 and 2): random sequences of the
//! rare operations, applied to the compact structures and to a plain reference that spells every
//! value out, compared after every step (and across a save and load).
//!
//! `cargo test --release --test memory_fuzz -- --nocapture`

use fv_mind_lab::graph::{lt, tag, Anchor, Builder};
use fv_mind_lab::long::ck::{Ck, Cx};
use fv_mind_lab::rng::hash;
use fv_mind_lab::store::{Base, Expanded, Runtime, Store};
use fv_mind_lab::think::{Edge, Form};
use std::hash::Hasher;
use std::sync::Arc;

struct R(u64, u64);
impl R {
    fn n(&mut self, m: u64) -> u64 { self.1 += 1; hash(self.0, self.1, 7, 0xf022) % m.max(1) }
    fn chance(&mut self, pm: u64) -> bool { self.n(1000) < pm }
}

fn base() -> Arc<Base> {
    let mut b = Builder::new(11);
    let a = b.node("a", 0, 0, None);
    let c = b.node("c", 0, tag::PLACE, Some(Anchor::Place { x: 0, y: 0 }));
    let d = b.node("d", 0, 0, None);
    b.link(a, c, lt::KIND, 400); b.link(c, d, lt::NEAR, 300); b.link(d, a, lt::ASSOC, 200);
    Arc::new(Base::compile(b))
}

fn hash_of<S: Store>(s: &S) -> u64 { let mut h = fv_mind_lab::rng::StateHasher::new(1); s.hash_into(&mut h); h.finish() }

fn same(rt: &Runtime, ex: &Expanded, step: usize, what: &str) {
    assert_eq!(rt.len(), ex.len(), "step {step} ({what}): node counts");
    for u in 0..rt.len() as u32 {
        assert_eq!(rt.links_vec(u), ex.links_vec(u), "step {step} ({what}): links of {u}");
        let (mut a, mut b): (Vec<Edge>, Vec<Edge>) = (vec![], vec![]);
        rt.edges(u, &mut a); ex.edges(u, &mut b);
        assert_eq!(a.len(), b.len(), "step {step} ({what}): edges of {u}");
        for (x, y) in a.iter().zip(&b) { assert!(x.to == y.to && x.w == y.w && x.ty == y.ty && x.val == y.val && x.link == y.link, "step {step} ({what}): edge of {u}"); }
        assert_eq!(rt.anchor(u), ex.anchor(u));
    }
    assert_eq!(hash_of(rt), hash_of(ex), "step {step} ({what}): hash");
}

fn reload(rt: &mut Runtime, b: &Arc<Base>) -> Runtime {
    let mut c = Cx::writer();
    rt.ck(&mut c);
    let mut r2 = Runtime::new(b.clone());
    r2.set_near(Some(fv_mind_lab::people::species::near_weight));
    let mut c2 = Cx::reader(c.buf);
    r2.ck(&mut c2);
    assert!(!c2.bad() && c2.at_end());
    r2
}

/// Own links: distance links computed from anchors (L1). Every write, anchor move and removal is
/// mirrored on the expanded form, which stores every value.
#[test]
fn own_links_match_a_plain_store_through_random_operations() {
    let b = base();
    let near = fv_mind_lab::people::species::near_weight;
    let (mut moves, mut computed_max, mut reloads) = (0, 0, 0);
    for seed in 0..40u64 {
        let mut r = R(seed, 0);
        let mut rt = Runtime::new(b.clone());
        rt.set_near(Some(near));
        let mut ex = rt.expand();
        let span = if seed % 3 == 0 { 120 } else { 40 };
        for step in 0..2500 {
            let n = rt.len() as u32;
            let op = r.n(100);
            let what;
            if op < 12 || n < 6 {
                // A new node: mostly an anchored place.
                let anchored = r.chance(800);
                let a = anchored.then(|| Anchor::Place { x: (r.n(span) as i64 - span as i64 / 2) as i16, y: (r.n(span) as i64 - span as i64 / 2) as i16 });
                let t = if anchored { tag::PLACE } else { 0 };
                rt.add_node("n", 0, t, a, 5); ex.add_node("n", 0, t, a, 5);
                what = "add node";
            } else if op < 40 {
                // A link: mostly a distance link at the formula's weight (as `link_near` makes them).
                let (u, v) = (r.n(n as u64) as u32, r.n(n as u64) as u32);
                let ty = if r.chance(800) { lt::NEAR } else { [lt::FEELS, lt::ASSOC, lt::KIND, lt::AT][r.n(4) as usize] };
                let (pu, pv) = (rt.anchor(u), rt.anchor(v));
                let w = match (pu, pv) { (Some(a), Some(c)) if r.chance(850) => { let ((x1, y1), (x2, y2)) = (a.xy(), c.xy()); near(fv_mind_lab::mind::dist(x1, y1, x2, y2)) } _ => r.n(1001) as i32 };
                let lv = if r.chance(900) { 0 } else { r.n(2001) as i32 - 1000 };
                if rt.links_vec(u).len() < 200 { let k1 = rt.add_link(u, v, ty, w, lv); let k2 = ex.add_link(u, v, ty, w, lv); assert_eq!(k1, k2); }
                what = "add link";
            } else if op < 55 {
                // A write to an own link: the formula's weight, another weight, or a valence.
                let u = r.n(n as u64) as u32;
                let ls = rt.links_vec(u); let bd = rt.base_degree(u);
                if ls.len() > bd {
                    let l = ls[bd + r.n((ls.len() - bd) as u64) as usize];
                    match r.n(4) {
                        0 => { let w = rt.anchor(u).zip(rt.anchor(l.to)).map(|(a, c)| { let ((x1, y1), (x2, y2)) = (a.xy(), c.xy()); near(fv_mind_lab::mind::dist(x1, y1, x2, y2)) as i16 }).unwrap_or(5); rt.set_slow(l.key, w); ex.set_slow(l.key, w); }
                        1 => { let w = r.n(1001) as i16; rt.set_slow(l.key, w); ex.set_slow(l.key, w); }
                        2 => { let v = if r.chance(500) { 0 } else { r.n(2001) as i16 - 1000 }; rt.set_lval(l.key, v); ex.set_lval(l.key, v); }
                        _ => { let f = if r.chance(400) { 0 } else { r.n(400) as i16 }; rt.set_fast(l.key, f); ex.set_fast(l.key, f); }
                    }
                }
                what = "write";
            } else if op < 72 {
                // An anchor moves (or is set where it is), then (usually) the moved node's distance
                // links are written afresh both ways, as relinking a moved place does.
                let u = r.n(n as u64) as u32;
                let a = Anchor::Place { x: (r.n(span) as i64 - span as i64 / 2) as i16, y: (r.n(span) as i64 - span as i64 / 2) as i16 };
                let a = if r.chance(150) { rt.anchor(u).unwrap_or(a) } else { a };
                rt.set_anchor(u, a); ex.set_anchor(u, a);
                moves += 1;
                if r.chance(700) {
                    for v in 0..n {
                        let Some(w) = rt.anchor(u).zip(rt.anchor(v)).map(|(a, c)| { let ((x1, y1), (x2, y2)) = (a.xy(), c.xy()); near(fv_mind_lab::mind::dist(x1, y1, x2, y2)) as i16 }) else { continue };
                        for (p, q) in [(u, v), (v, u)] { if let Some(k) = rt.find(p, q, lt::NEAR) { assert_eq!(Some(k), ex.find(p, q, lt::NEAR)); rt.set_slow(k, w); ex.set_slow(k, w); } }
                    }
                }
                what = "move";
            } else if op < 78 {
                let u = r.n(n as u64) as u32;
                rt.remove_anchor(u); ex.remove_anchor(u);
                what = "remove anchor";
            } else if op < 92 {
                // A removal: later links (and their fast weights) shift down a position.
                let u = r.n(n as u64) as u32;
                let ls = rt.links_vec(u); let bd = rt.base_degree(u);
                if ls.len() > bd { let l = ls[bd + r.n((ls.len() - bd) as u64) as usize]; rt.remove_link(l.key); ex.remove_link(l.key); }
                what = "remove link";
            } else {
                rt = reload(&mut rt, &b);
                reloads += 1;
                what = "save and load";
            }
            same(&rt, &ex, step, what);
            computed_max = computed_max.max(rt.ov.added.counts().0);
        }
        // Back to a plain store and in again: the same values.
        let back = ex.compile(&b);
        for u in 0..rt.len() as u32 { assert_eq!(back.links_vec(u), rt.links_vec(u)); }
    }
    println!("own links: 40 seeds x 2500 steps agree; {moves} anchor moves, {reloads} save-and-loads; at most {computed_max} computed links in one store");
    assert!(computed_max > 150);
}

fn dense_hash<T: std::hash::Hash>(x: &T) -> u64 { let mut h = fv_mind_lab::rng::StateHasher::new(3); x.hash(&mut h); h.finish() }
fn std_hash<T: std::hash::Hash>(x: &T) -> u64 { let mut h = std::collections::hash_map::DefaultHasher::new(); x.hash(&mut h); h.finish() }
fn ck_bytes<T: Ck>(x: &mut T) -> Vec<u8> { let mut c = Cx::writer(); x.ck(&mut c); c.buf }

/// Expectation rows (S3): sparse rows against dense ones, through sets (to zero and back), the
/// nightly fade and the learning decay, hashing (two hashers) and checkpoints.
#[test]
fn sparse_rows_match_dense_ones() {
    use fv_mind_lab::mind::Row;
    let mut n = 0;
    for seed in 0..200u64 {
        let mut r = R(seed, 0);
        let w = [0usize, 1, 2, 508, 30][r.n(5) as usize];
        let (mut sp, mut de) = (vec![Row::zeros(w); 3], vec![vec![0i16; w]; 3]);
        for _ in 0..400 {
            let i = r.n(3) as usize;
            if w == 0 { break; }
            match r.n(5) {
                0 | 1 => { let k = r.n(w as u64) as usize; let v = if r.chance(300) { 0 } else { r.n(2001) as i16 - 1000 }; sp[i].set(k, v); de[i][k] = v; }
                2 => { let rr = r.n(300) as i32; sp[i].map(|_, e| if e > 0 { e - ((e as i32 * rr + 999) / 1000) as i16 } else { e }); for e in de[i].iter_mut() { if *e > 0 { *e -= ((*e as i32 * rr + 999) / 1000) as i16; } } }
                3 => { let seen: Vec<usize> = (0..3).map(|_| r.n(w as u64) as usize).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
                       sp[i].map(|k, x| if seen.binary_search(&k).is_err() { x - x / 64 } else { x }); for &k in &seen { let x = sp[i][k]; sp[i].set(k, x + (1000 - x) / 32); }
                       for (k, x) in de[i].iter_mut().enumerate() { if seen.binary_search(&k).is_err() { *x -= *x / 64; } } for &k in &seen { de[i][k] += (1000 - de[i][k]) / 32; } }
                _ => { sp[i].clear(); de[i].iter_mut().for_each(|x| *x = 0); }
            }
            for j in 0..3 { assert_eq!(sp[j].iter().copied().collect::<Vec<_>>(), de[j]); assert_eq!(sp[j].held(), de[j].iter().filter(|&&x| x != 0).count()); for k in 0..w + 2 { assert_eq!(sp[j].get(k), de[j].get(k)); } }
            assert_eq!(dense_hash(&sp), dense_hash(&de)); assert_eq!(std_hash(&sp), std_hash(&de));
            let b = ck_bytes(&mut sp); assert_eq!(b, ck_bytes(&mut de));
            let mut back: Vec<Row> = vec![]; let mut c = Cx::reader(b); back.ck(&mut c); assert!(!c.bad() && c.at_end()); assert_eq!(back, sp);
            n += 1;
        }
    }
    println!("sparse rows: {n} steps agree with dense rows");
}

/// Models of others (S4): sparse against a dense list, through touches, nights, resets.
#[test]
fn sparse_models_match_dense_ones() {
    use fv_mind_lab::people::tom::{Model, Models};
    for seed in 0..100u64 {
        let mut r = R(seed, 0);
        let n = 1 + r.n(40) as usize;
        let (mut sp, mut de) = (Models::new(n), vec![Model::default(); n]);
        for _ in 0..300 {
            let j = r.n(n as u64) as usize;
            match r.n(6) {
                0 => { let (k, ch) = (r.chance(500), r.n(5) as usize); sp[j].check(ch, k); de[j].check(ch, k); }
                1 => { let (p, t) = (r.n(8) as i16 - 1, r.n(3) as usize); let tick = r.n(9999) as u32; let a = sp[j].sighting(p, t, 1, tick); let b = de[j].sighting(p, t, 1, tick); assert_eq!(a, b); }
                2 => { sp.night(); for m in de.iter_mut() { m.night(); } }
                3 => { sp.reset(j); de[j] = Model::default(); }
                4 => { let t = r.n(3) as usize; assert_eq!(fv_mind_lab::people::tom::predict_where(&sp, j, t), { let d = Models::from_dense(de.clone()); fv_mind_lab::people::tom::predict_where(&d, j, t) }); }
                _ => { let _ = &sp[j]; }
            }
            assert!(sp.iter().eq(de.iter()));
            assert!(sp.touched() <= n);
            let a = ck_bytes(&mut sp); let mut dd = de.clone(); assert_eq!(a, ck_bytes(&mut dd));
            let h1 = { let mut h = fv_mind_lab::rng::StateHasher::new(1); for m in sp.iter() { std::hash::Hash::hash(m, &mut h); } h.finish() };
            let h2 = { let mut h = fv_mind_lab::rng::StateHasher::new(1); for m in de.iter() { std::hash::Hash::hash(m, &mut h); } h.finish() };
            assert_eq!(h1, h2);
        }
    }
}

/// Whole minds: the rare paths of a map (new places, anchors that move and relink, expectations
/// written and faded, places going dormant and waking, sometimes after a partner moved, links
/// faded and removed, saves and loads) on the runtime form (computed distance links, sparse rows)
/// against the expanded form (every link stored), compared by state hash after every step.
#[test]
fn minds_on_both_forms_agree_through_dormancy_wakes_and_moves() {
    use fv_mind_lab::mind::{Mind, Temperament, PRUNE_NIGHTS};
    let sp = fv_mind_lab::people::species::village_people(6);
    let (mut colds, mut wakes, mut moves) = (0u32, 0u32, 0u32);
    for seed in 0..24u64 {
        let mut r = R(seed, 1);
        let mut a = Mind::new(&sp.species, Temperament::MEDIUM, 40 + seed);
        a.cfg.own_fade[lt::FEELS as usize] = 200; a.cfg.own_fade[lt::ASSOC as usize] = 150;
        let mut b = a.expand();
        let nk = a.kinds.len();
        let span = if seed % 2 == 0 { 30 } else { 90 };
        for step in 0..500 {
            let np = a.place_nodes.len();
            let op = r.n(100);
            if op < 25 || np < 3 {
                let (x, y) = (r.n(span) as i32 - span as i32 / 2, r.n(span) as i32 - span as i32 / 2);
                let p1 = a.add_place("p", x, y, None); let p2 = b.add_place("p", x, y, None); assert_eq!(p1, p2);
            } else if op < 40 {
                // An anchor moves and the place is relinked to every other (as `correct_map` does).
                let pi = r.n(np as u64) as usize;
                if a.place_learnt(pi) {
                    let (x, y) = (r.n(span) as i16 - span as i16 / 2, r.n(span) as i16 - span as i16 / 2);
                    let pn = a.place_nodes[pi];
                    a.store.set_anchor(pn, Anchor::Place { x, y }); b.store.set_anchor(pn, Anchor::Place { x, y });
                    if r.chance(800) { for q in 0..np { a.link_near(pi, q); b.link_near(pi, q); } }
                    moves += 1;
                }
            } else if op < 55 {
                let pi = r.n(np as u64) as usize; let k = r.n((nk * 2) as u64) as usize;
                let v = if r.chance(400) { 0 } else { r.n(1000) as i16 };
                a.expect[pi].set(k, v); b.expect[pi].set(k, v);
            } else if op < 65 {
                // Learning writes on own links (valence too, which stores a distance link).
                let u = a.place_nodes[r.n(np as u64) as usize];
                let ls = a.store.links_vec(u); let bd = a.store.base_degree(u);
                if ls.len() > bd {
                    let l = ls[bd + r.n((ls.len() - bd) as u64) as usize];
                    if r.chance(500) { let w = r.n(600) as i16; a.store.set_slow(l.key, w); b.store.set_slow(l.key, w); } else { let v = r.n(400) as i16 - 200; a.store.set_lval(l.key, v); b.store.set_lval(l.key, v); }
                }
            } else if op < 75 {
                // A night: forgetting, expectations fading, then dormancy for places long unseen.
                a.nights += 1; b.nights += 1;
                if a.place_seen.len() < np { a.place_seen.resize(np, 0); b.place_seen.resize(np, 0); }
                if r.chance(500) { a.nights += PRUNE_NIGHTS; b.nights += PRUNE_NIGHTS; }
                assert_eq!(a.fade_own(), b.fade_own());
                a.fade_expectations(); b.fade_expectations();
                let (c1, c2) = (a.go_dormant(), b.go_dormant()); assert_eq!(c1, c2); colds += c1;
            } else if op < 88 {
                // A cue at a dormant place (or one moved meanwhile): it wakes, with its links.
                let cold: Vec<u32> = a.cold.iter().filter(|d| d.place.is_some()).map(|d| d.node).collect();
                if !cold.is_empty() {
                    let x = cold[r.n(cold.len() as u64) as usize];
                    if r.chance(500) { let (wa, wb) = (a.revive(x), b.revive(x)); assert_eq!(wa, wb); wakes += 1; }
                    else { let (ax, ay) = a.cold.iter().find(|d| d.node == x).unwrap().anchor.unwrap().xy(); let p1 = a.add_place("p", ax + 1, ay, None); let p2 = b.add_place("p", ax + 1, ay, None); assert_eq!(p1, p2); wakes += 1; }
                }
            } else {
                // A save and load of the runtime mind.
                let mut c = Cx::writer(); a.ck(&mut c);
                let mut fresh = Mind::new(&sp.species, Temperament::MEDIUM, 40 + seed);
                let mut c2 = Cx::reader(c.buf); fresh.ck(&mut c2); assert!(!c2.bad() && c2.at_end());
                a = fresh;
            }
            assert_eq!(a.state_hash(), b.state_hash(), "seed {seed} step {step}: the forms disagree");
        }
    }
    println!("minds: 24 seeds x 500 steps agree; {colds} nodes went dormant, {wakes} wakes, {moves} anchor moves");
    assert!(colds > 100 && wakes > 100);
}

/// Dormant records (L2): packed into a blob and back, the same values in the same order, hashed
/// and saved as the plain record was (its derived hash, its field-by-field checkpoint).
#[test]
fn dormant_blobs_round_trip_and_hash_as_plain_records() {
    use fv_mind_lab::mind::{Cold, Dormant, Row};
    #[derive(Hash)]
    struct Plain { node: u32, anchor: Option<Anchor>, val: i16, place: Option<u32>, expect: Vec<i16>, entity: Option<(u32, u16)>, out: Vec<(u32, u8, i16, i16)>, inl: Vec<(u32, u8, i16, i16)>, since: u32 }
    for seed in 0..3000u64 {
        let mut r = R(seed, 9);
        let node = r.n(5000) as u32;
        let w = [0usize, 508, 30][r.n(3) as usize];
        let mut dense = vec![0i16; w];
        for _ in 0..r.n(12) { if w > 0 { dense[r.n(w as u64) as usize] = r.n(2001) as i16 - 1000; } }
        let mut expect = Row::zeros(w); for (k, &v) in dense.iter().enumerate() { expect.set(k, v); }
        let link = |r: &mut R| (r.n(70000) as u32, r.n(10) as u8, r.n(1001) as i16 - if r.chance(100) { 1000 } else { 0 }, if r.chance(800) { 0 } else { r.n(2001) as i16 - 1000 });
        let out: Vec<_> = (0..r.n(300)).map(|_| link(&mut r)).collect();
        let inl: Vec<_> = (0..r.n(300)).map(|_| link(&mut r)).collect();
        let anchor = if r.chance(800) { Some(Anchor::Place { x: r.n(600) as i16 - 300, y: r.n(600) as i16 - 300 }) } else { None };
        let entity = r.chance(300).then(|| (r.n(1 << 30) as u32, r.n(256) as u16));
        let (val, place, since) = (r.n(2001) as i16 - 1000, r.chance(500).then(|| r.n(900) as u32), r.n(9000) as u32);
        let c = Cold { val, expect, entity, out: out.clone(), inl: inl.clone() };
        let mut d = Dormant::new(node, anchor, place, since, &c);
        assert_eq!(d.thaw(), c);
        let mut p = Plain { node, anchor, val, place, expect: dense.clone(), entity, out, inl, since };
        assert_eq!(dense_hash(&d), dense_hash(&p)); assert_eq!(std_hash(&d), std_hash(&p));
        let a = ck_bytes(&mut d);
        let b = { let mut cx = Cx::writer(); p.node.ck(&mut cx); p.anchor.ck(&mut cx); p.val.ck(&mut cx); p.place.ck(&mut cx); p.expect.ck(&mut cx); p.entity.ck(&mut cx); p.out.ck(&mut cx); p.inl.ck(&mut cx); p.since.ck(&mut cx); cx.buf };
        assert_eq!(a, b);
        let mut back = Dormant::new(0, None, None, 0, &Cold::default()); let mut cx = Cx::reader(a); back.ck(&mut cx); assert!(!cx.bad() && cx.at_end()); assert_eq!(back, d);
    }
}
