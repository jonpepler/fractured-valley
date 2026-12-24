//! Great tit chicks live through the night they hatch and most of the nest, in a small wood at
//! ordinary density. (Every one of 328 starved on its first night, once parents rightly stopped
//! feeding in the dark: it burned as a flying adult does for its size.)
//!
//! **The first four days are judged closely:** that is where the fault was, and what a chick burns and its
//! parents bring decide it. Later losses hang on that year's caterpillars and on the fledglings' own
//! foraging, which are for the long runs' young-survival figures, so by day 170, some weeks out of the
//! nest, the test only asks that a third are left.
use fv_wildlife::brain::MindBrain;
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;

#[test]
fn chicks_live_through_their_first_nights() {
    let mut s = Sim::new(4, 64, 64);
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    for k in 0..10u64 {
        let x = (fv_mind_lab::rng::hash(4, k, 1, 0xf0) % w as u64) as i32;
        let y = (fv_mind_lab::rng::hash(4, k, 2, 0xf0) % h as u64) as i32;
        s.place(TIT_I, k % 2 == 0, 400, x, y);
    }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    let (mut born, mut at3) = (0, 0);
    while s.day() < 170 {
        s.step(&mut b);
        born = s.diag.life.iter().filter(|e| e.sp == TIT_I && e.cause.is_none()).count();
        if s.day() == 124 { at3 = s.animals.iter().filter(|a| a.sp == TIT_I && a.age_d(s.tick) < 100).count(); }
    }
    let ages: Vec<u32> = s.diag.life.iter().filter(|e| e.sp == TIT_I && e.cause.is_some()).map(|e| e.age_d).collect();
    println!("born {born}, alive at day 124 {at3}, at 170 {}, ages at death {ages:?}", s.count(TIT_I) - 10);
    assert!(born > 0 && at3 * 10 >= born * 8, "{at3} of {born} chicks lived four days");
    let left = s.count(TIT_I).saturating_sub(10);
    assert!(left * 3 >= born, "{left} of {born} left at day 170");
}
