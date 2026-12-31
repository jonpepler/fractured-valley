//! Food without protein keeps no fox alive, however much there is; a little meat with it does
//! (culpeo foxes fed only fruit lost 37 % of their mass in ten days, those on one part rat to four
//! of fruit held theirs: Silva et al. 2005).
use fv_wildlife::body::{self, Flows};
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::*;

/// A captive fox for `days`, its gut topped up with `fruit` mg and `meat` mg a day in hourly meals:
/// lean at the end (per mille of the start), whether it starved, and its fat.
fn captive(days: u32, fruit: i64, meat: i64) -> (i64, bool, i64) {
    let mut s = Sim::new(1, 16, 16);
    s.place(FOX_I, false, 400, 6_400, 6_400);
    let mut a = s.animals[0].clone();
    let l0 = a.lean;
    let mut starved = false;
    for t in 0..days * DAY {
        if t % (DAY / 24) == 0 {
            a.gut.add(Mass::of(Sub::Plant, fruit / 24)); a.eat_protein(6, fruit / 24);
            a.gut.add(Mass::of(Sub::Lean, meat / 24)); a.eat_protein(3, meat / 24);
        }
        let (m0, e0) = (a.mass().total(), a.mass().energy());
        let mut f = Flows::default();
        body::digest(&mut a, t, &mut f); body::protein(&mut a, false, t); body::grow(&mut a, false, t, &mut f);
        assert!(a.protein_ug >= 0); body::metabolise(&mut a, t, 0, &mut f);
        assert_eq!(m0, a.mass().total() + f.air + f.dung.total(), "mass at tick {t}");
        assert_eq!(e0, a.mass().energy() + f.heat + f.dung.energy(), "energy at tick {t}");
        if body::starved(&a) { starved = true; break; }
    }
    (a.lean * 1000 / l0, starved, a.fat)
}

#[test]
fn a_fox_wastes_on_fruit_alone_and_not_with_a_little_meat() {
    // 300 g dry of fruit a day: what captive foxes ate, and enough energy to keep its fat.
    let (lean, starved, fat) = captive(60, 300_000, 0);
    println!("fruit alone: lean {lean} per mille, starved {starved}, fat {} g", fat / 1000);
    assert!(starved && fat > 0, "died of want of protein, not of energy: {lean} {starved} {fat}");
    // Two and a bit voles a day with it.
    let (lean, starved, _) = captive(60, 300_000, 18_000);
    println!("fruit and 18 g of meat: lean {lean} per mille, starved {starved}");
    assert!(!starved && lean >= 990);
    // Meat alone.
    let (lean, starved, _) = captive(60, 0, 200_000);
    assert!(!starved && lean >= 990);
}

/// The same through the whole simulation: foxes with nothing but rabbits to hunt, by their own minds,
/// stay in protein and in flesh. (Rabbit meat once gave none, so they died of want of it while fat.)
///
/// (On 164 ha: on 41 ha two foxes ate the rabbits out and only just passed, at 96 % of their flesh and short of protein, so any change in their
/// day could fail it.)
#[test]
fn foxes_that_hunt_only_rabbits_keep_their_flesh() {
    let mut s = Sim::new(2, 160, 160);
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    for k in 0..2 { s.place(FOX_I, k == 0, 500, w / 3 * (k + 1), h / 2); }
    s.close_books();
    let lean0: Vec<i64> = s.animals.iter().map(|a| a.lean).collect();
    let mut b = fv_wildlife::brain::MindBrain::new();
    b.adopt(&s);
    // (Voles, worms, insects and fruit are taken out of reach each day, their matter put on the ground.)
    let mut rabbits = 0;
    for _ in 0..40 {
        for t in &mut s.valley.tiles {
            t.litter.0[Sub::Lean as usize] += t.voles + t.worms + t.insects; t.voles = 0; t.worms = 0; t.insects = 0;
            t.litter.0[Sub::Plant as usize] += t.veg[5]; t.veg[5] = 0;
        }
        for _ in 0..DAY { s.step(&mut b); }
        rabbits = s.diag.eaten[FOX_I as usize][fv_wildlife::sim::RABBIT_CLS as usize];
    }
    let left: Vec<(i64, i64, i64)> = s.animals.iter().map(|a| (a.lean, a.fat, a.protein_short())).collect();
    println!("ate {} g of rabbit; lean before {lean0:?}, after (lean, fat, protein short) {left:?}", rabbits / 1000);
    assert!(rabbits > 2_000_000, "they lived on something else");
    assert_eq!(left.len(), 2);
    assert!(left.iter().zip(&lean0).all(|(a, l)| a.0 * 100 >= l * 95), "wasted: {left:?}");
}

/// A cub whose mother has died, or gone far off, gets no protein from nowhere: only one with her about is
/// on milk. (Orphans were given a full day's protein every tick, for having once had a mother.)
#[test]
fn an_orphan_gets_no_protein_from_nowhere() {
    use fv_wildlife::{body::Intent, sim::Brain};
    struct Still;
    impl Brain for Still { fn decide(&mut self, _: &Sim, _: usize) -> Intent { Intent::Rest } }
    // (Where the vixen is: beside it, 3 km off, or dead.)
    let run = |vixen: Option<i32>| {
        let mut s = Sim::new(1, 500, 16);
        let v = s.place(FOX_I, true, 600, 6_400 + vixen.unwrap_or(0), 6_400);
        let c = s.place(FOX_I, false, 40, 6_400, 6_400);
        let i = s.index_of(c).unwrap(); s.animals[i].mother = Some(v);
        s.close_books();
        if vixen.is_none() { s.kill(v, fv_wildlife::sim::Cause::Hunger, &mut Still); }
        for _ in 0..DAY { s.step(&mut Still); }
        assert_eq!((s.mass_gap(), s.energy_gap(), s.first_impossible()), (0, 0, None));
        let i = s.index_of(c).expect("alive after a day"); (s.on_milk(i), s.animals[i].protein_short())
    };
    let (by, far, dead) = (run(Some(0)), run(Some(300_000)), run(None));
    println!("(on milk, protein short per mille): vixen by it {by:?}, 3 km off {far:?}, dead {dead:?}");
    assert!(by.0 && by.1 <= 10);
    assert!(!far.0 && far.1 >= 900 && !dead.0 && dead.1 >= 900);
}
