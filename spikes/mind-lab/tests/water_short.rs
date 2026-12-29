//! Known gap (lead note bbun; store `research/mind-lab/runs/e-wants/`): in the game arm adults
//! spend much of the day well behind on water. Past 2% of body weight short, work suffers (the
//! ACSM's 2007 position stand on exercise and fluid replacement aims to keep loss under 2%; most
//! endurance studies find a fall past it). Here a 60 kg adult is taken, so 2% is 1200 ml short.
//! Over 150 days of seeds 1-4 it was 45% of adult hours, three quarters of them more than 3 km from
//! the hut. The bar below, one hour in ten, is a guess: no source gives how long people go 2%
//! short in a day.

use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM};
use fv_mind_lab::wild::world::{DAY_S, TICK};

/// Adult hours (on the hour) past `ml` short, and all adult hours, over `days` of seed 1.
fn short_hours(ml: i32, days: u64) -> (u64, u64) {
    let mut s = Sim::build(&Spec::new(&expand_mode(GAME_ARM), 1, days as u32 + 1));
    let (mut past, mut all) = (0, 0);
    for t in 0..days * (DAY_S / TICK) {
        let o: Vec<usize> = (0..s.folk.len()).collect();
        s.step(1, &o);
        if (t * TICK) % 3600 >= TICK { continue; }
        for i in 0..s.w.bodies.len() {
            let b = &s.w.bodies[i];
            if !b.alive || b.wanderer || s.w.age(i) < 16 * 365 { continue; }
            all += 1;
            if b.dry >= ml { past += 1; }
        }
    }
    (past, all)
}

#[test]
#[should_panic(expected = "adults are past 2% short of water")]
fn adults_are_seldom_two_per_cent_short_of_water() {
    let (past, all) = short_hours(1200, 10);
    assert!(all > 0);
    assert!(past * 10 < all, "adults are past 2% short of water in {past} of {all} adult hours");
}
