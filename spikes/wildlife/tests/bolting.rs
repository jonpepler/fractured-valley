//! An animal that bolts from a fox is where its run took it, and has paid for the run.
use fv_wildlife::{body::{Animal, Food, Intent}, sim::{Brain, Sim}, species::*};

/// The fox goes for the hare whenever it is within `near` cm; the hare feeds where it is.
struct Rush { fox: u32, hare: u32, near: i64, rushes: u32 }
impl Brain for Rush {
    fn decide(&mut self, s: &Sim, i: usize) -> Intent {
        let a = &s.animals[i];
        if a.id == self.hare { return Intent::Forage { x: a.x, y: a.y, food: Food::Tissue(0) } }
        let Some(h) = s.index_of(self.hare).map(|h| &s.animals[h]) else { return Intent::Rest };
        if a.id == self.fox && dist_cm(a, h) <= self.near { self.rushes += 1; Intent::Chase { target: self.hare } } else { Intent::Rest }
    }
}
fn dist_cm(a: &Animal, b: &Animal) -> i64 { let (x, y) = ((a.x - b.x) as i64, (a.y - b.y) as i64); fv_wildlife::units::isqrt(x * x + y * y) }
fn scene(seed: u64, age: u32, hare: (i32, i32), fox: (i32, i32)) -> (Sim, Rush) {
    let mut s = Sim::new(seed, 200, 200);
    let h = s.place(HARE_I, false, age, hare.0, hare.1);
    let f = s.place(FOX_I, false, 500, fox.0, fox.1);
    s.close_books();
    (s, Rush { fox: f, hare: h, near: 6_000, rushes: 0 })
}
fn exact(s: &Sim) { assert_eq!((s.mass_gap(), s.energy_gap(), s.first_impossible()), (0, 0, None)); }

#[test]
fn a_hare_that_bolts_stays_where_it_ran_to() {
    for seed in 0..12 {
        let (mut s, mut b) = scene(seed, 300, (80_000, 80_000), (86_000, 80_000));
        s.step(&mut b);
        exact(&s);
        let (h, f) = (&s.animals[s.index_of(b.hare).unwrap()], &s.animals[s.index_of(b.fox).unwrap()]);
        // It feeds until the fox is 20 m off, then runs straight away from it.
        assert!(h.x < 80_000 - 2_000, "seed {seed}: the hare is at {}, {}, where it fed", h.x, h.y);
        assert!(h.x < f.x, "seed {seed}: the fox ran past it");
        assert_eq!(h.moved, 80_000 - h.x, "seed {seed}");
    }
}

/// A fox that looks for the hare where it fed, and a hare that runs from a fox near by. (Put back where it had fed, the hare was rushed
/// at again and again: one fox went for one leveret 1,184 times in five days.)
#[test]
fn a_fox_does_not_rush_again_and_again_at_the_place_a_hare_left() {
    struct Back(Rush);
    impl Brain for Back {
        fn decide(&mut self, s: &Sim, i: usize) -> Intent {
            let at = |id: u32| &s.animals[s.index_of(id).unwrap()];
            let (f, d) = (at(self.0.fox), dist_cm(at(self.0.fox), at(self.0.hare)));
            match self.0.decide(s, i) {
                Intent::Forage { .. } if d <= 3_000 => Intent::Flee { from_x: f.x, from_y: f.y, far: i32::MAX },
                Intent::Rest if s.animals[i].id == self.0.fox => Intent::Walk { x: 80_000, y: 80_000 },
                does => does,
            }
        }
    }
    for seed in 0..12 {
        let (mut s, b) = scene(seed, 300, (80_000, 80_000), (86_000, 80_000));
        let mut b = Back(b);
        for _ in 0..100 { s.step(&mut b); exact(&s); }
        assert!(b.0.rushes <= 2, "seed {seed}: {} rushes in 25 minutes", b.0.rushes);
    }
}

/// The run is paid for from its own body: the same hare left alone owes less.
#[test]
fn a_hare_pays_for_its_run() {
    let spent = |near: i64| {
        let (mut s, mut b) = scene(3, 300, (80_000, 80_000), (86_000, 80_000));
        b.near = near;
        let of = |s: &Sim| { let h = &s.animals[s.index_of(b.hare).unwrap()]; (h.fat, h.lean, h.owed_mj) };
        let before = of(&s);
        for _ in 0..4 { s.step(&mut Rush { ..b }); exact(&s); }
        let after = of(&s);
        before.0 - after.0
    };
    let (chased, left) = (spent(6_000), spent(0));
    assert!(chased > left, "chased it burnt {chased} mg of fat, left alone {left}");
}

/// A leveret lying up sits tight till the fox is on it. One that slips the strike runs, and pays as well.
#[test]
fn a_leveret_that_slips_the_strike_pays_for_its_run() {
    struct Lies(Rush);
    impl Brain for Lies { fn decide(&mut self, s: &Sim, i: usize) -> Intent { if s.animals[i].id == self.0.hare { Intent::Rest } else { self.0.decide(s, i) } } }
    let mut slipped = 0;
    for seed in 0..24 {
        let (mut s, b) = scene(seed, 10, (60_000, 80_000), (63_000, 80_000));
        let i = s.index_of(b.hare).unwrap();
        s.animals[i].mother = Some(u32::MAX - 1);
        s.animals[i].intent = Intent::Rest;
        let mut b = Lies(b);
        s.step(&mut b);
        exact(&s);
        let Some(h) = s.index_of(b.0.hare).map(|h| &s.animals[h]) else { continue };
        let ran = (h.x - 60_000).abs();
        assert!(ran > 500, "seed {seed}: it ran {ran} cm");
        assert!(h.owed_mj >= h.species().body.walk_mj_cm * ran as i64 * h.lean / h.species().body.lean_mg, "seed {seed}: it ran {ran} cm and owes {} mJ", h.owed_mj);
        slipped += 1;
    }
    assert!(slipped > 3, "{slipped} slipped the strike");
}

#[test]
fn a_hare_that_bolts_in_a_corner_stays_in_the_valley() {
    for seed in 0..12 {
        let (mut s, mut b) = scene(seed, 300, (300, 200), (6_000, 5_000));
        for _ in 0..20 {
            s.step(&mut b);
            exact(&s);
            let h = &s.animals[s.index_of(b.hare).unwrap()];
            assert!(h.x >= 0 && h.y >= 0 && h.x < s.valley.width_cm() && h.y < s.valley.height_cm(), "seed {seed}: at {}, {}", h.x, h.y);
        }
    }
}
