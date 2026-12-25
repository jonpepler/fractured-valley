//! Roe deer and hares, minds bounded as in the full runs, come through forty winter days: none starves.
//! (A setting of the mind that made animals forget places in plain sight kept them frightened and unfed: 45 grown deer
//! starved in two full valleys, with every other test passing. In this valley one starved.)
use fv_wildlife::{brain::MindBrain, sim::Sim, species::*};

#[test]
fn grazers_come_through_forty_winter_days() {
    for seed in [2u64, 3] {
        let mut s = Sim::new(seed, 100, 100);
        let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
        let mut k = 0u64;
        for (sp, n) in [(ROE_I, 10u32), (HARE_I, 14)] {
            for j in 0..n {
                k += 1;
                let at = |i, m: i32| (fv_mind_lab::rng::hash(seed, k, i, 0xf0) % m as u64) as i32;
                s.place(sp, j % 2 == 0, 700, at(1, w), at(2, h));
            }
        }
        s.close_books();
        let mut b = MindBrain::new();
        b.bounded = true;
        b.adopt(&s);
        while s.day() < 40 { s.step(&mut b); }
        let starved = s.stats.deaths[ROE_I as usize][0] + s.stats.deaths[HARE_I as usize][0];
        let mean = s.animals.iter().map(|a| a.condition()).sum::<i64>() / s.animals.len() as i64;
        let thin = s.animals.iter().filter(|a| a.condition() < 500).count();
        println!("seed {seed}: starved {starved}, mean fat {mean}, {thin} under half their most");
        // (A stability check: this winter is a mild one. How many are thin is printed, not held to a number, as we have no source.)
        assert_eq!(starved, 0, "seed {seed}");
        assert_eq!((s.mass_gap(), s.energy_gap()), (0, 0));
    }
}
