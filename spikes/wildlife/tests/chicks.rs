//! Great tit chicks live through the night they hatch and most of the nest, in a small wood at
//! ordinary density. (Every one of 328 starved on its first night, once parents rightly stopped
//! feeding in the dark: it burned as a flying adult does for its size.)
//!
//! **The first four days are judged closely:** that is where the fault was, and what a chick burns and its
//! parents bring decide it. Later losses hang on that year's caterpillars and on the fledglings' own
//! foraging, which are for the long runs' young-survival figures, so the test only asks
//! that half leave the nest. Broods hatch on days of their own (`sim::LAY_SPREAD_D`).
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
    while s.day() < 180 { s.step(&mut b); }
    let chicks: Vec<(u32, u32)> = s.diag.life.iter().filter(|e| e.sp == TIT_I && e.cause.is_none()).map(|e| (e.id, e.day)).collect();
    let died: Vec<(u32, u32)> = s.diag.life.iter().filter(|e| e.sp == TIT_I && e.cause.is_some() && chicks.iter().any(|c| c.0 == e.id)).map(|e| (e.id, e.age_d)).collect();
    let (born, lost4, lost_in_nest) = (chicks.len(), died.iter().filter(|d| d.1 < 4).count(), died.iter().filter(|d| d.1 < 19).count());
    let mut days: Vec<u32> = chicks.iter().map(|c| c.1).collect(); days.dedup();
    println!("born {born} on days {days:?}; died {lost4} in four days, {lost_in_nest} in the nest, {} by day 180", died.len());
    assert!(born > 0 && lost4 * 10 <= born * 2, "{lost4} of {born} chicks died within four days");
    assert!(lost_in_nest * 2 <= born, "{lost_in_nest} of {born} died in the nest");
    assert!(days.len() > 1 && days.iter().all(|d| (120..=161).contains(d)), "hatched on {days:?}");
    // By day 180 most have been out of the nest over 20 days, in which 47 % die (`fv_kinds::Family::other_deaths_ppm`): a quarter to
    // three quarters of those that left it are alive. (Wide, for some thirty chicks.)
    let (left, alive) = (born - lost_in_nest, born - died.len());
    assert!((left..=left * 3).contains(&(alive * 4)), "{alive} of {left} that left the nest are alive on day 180");
}
