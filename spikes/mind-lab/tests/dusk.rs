//! Known gap (lead note jod7; store `research/mind-lab/runs/wayback-year/`): adults are far out at
//! nightfall. On the base, adults are 3.9-4.9 km from their hut at 20:00 on average over a year,
//! 61-65% of them over 1 km (seeds 1-3, from 20 March). Foragers are central-place foragers: they
//! go out by day and bring food back to camp (Marlowe 2006, "Central place provisioning: the Hadza
//! as an example", in Hohmann et al., *Feeding Ecology in Apes and Other Primates*). `wayback`
//! brought them 15-25% nearer but cost hunger, so it stays off: it is no cure.
//! Counted at 21:00 each day from the third: adults (16 y and over, not wanderers) more than 1 km
//! from every hut and every lit hearth: 39% on seeds 1-2 over 20 days from 20 March. It is closed
//! when at most 10% are (a marked guess), on the same seeds and days.
use fv_mind_lab::wild::fixed::dist;
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM_29DEC as GAME_ARM};
use fv_mind_lab::wild::world::{What, DAY_S};

/// (Adults counted at 21:00, and of them those over 1 km from every hut and lit hearth.)
fn far_at_nightfall(seed: u64, days: u64) -> (u64, u64) {
    let mut s = Sim::build(&Spec::new(&expand_mode(GAME_ARM), seed, days as u32 + 1));
    let o: Vec<usize> = (0..s.folk.len()).collect();
    let (mut n, mut far) = (0, 0);
    while s.w.t / DAY_S < days {
        s.step(1, &o);
        if s.w.t / DAY_S < 3 || s.w.t % DAY_S != 21 * 3600 { continue; }
        let w = &s.w;
        let shelter: Vec<(i32, i32)> = w.places.iter().filter(|q| matches!(q.what, What::Hut(_)) || (matches!(q.what, What::Hearth(_)) && q.lit)).map(|q| (q.x, q.y)).collect();
        for (i, b) in w.bodies.iter().enumerate() {
            if !b.alive || b.wanderer || w.age(i) < 16 * 365 { continue; }
            n += 1;
            if shelter.iter().all(|&(x, y)| dist((b.x - x) as i64, (b.y - y) as i64) > 1000) { far += 1; }
        }
    }
    (n, far)
}

#[test]
#[should_panic(expected = "adults are far from shelter at nightfall")]
fn adults_are_near_a_hut_or_a_fire_at_nightfall() {
    let mut t = (0, 0);
    for seed in [1, 2] { let x = far_at_nightfall(seed, 20); t = (t.0 + x.0, t.1 + x.1); }
    eprintln!("adults at 21:00, far {t:?}");
    assert!(t.0 > 500, "enough adults counted: {t:?}");
    assert!(t.1 * 10 <= t.0, "adults are far from shelter at nightfall: {} of {} ({}%) over 1 km from every hut and lit hearth, at most 10% wanted", t.1, t.0, t.1 * 100 / t.0);
}
