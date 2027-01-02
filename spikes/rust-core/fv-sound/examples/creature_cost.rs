//! What a crowd's sounds cost to work out: `creature_cost PEOPLE TICKS`.
use fv_body::{body::*, units::*, Act as Does, Bodies};
use fv_sound::creatures::Creatures;
use fv_sound::scenes::{field, Lie};
use fv_sound::{hear_in, Rooms};

fn main() {
    let a: Vec<u64> = std::env::args().skip(1).filter_map(|x| x.parse().ok()).collect();
    let (n, ticks) = (a.first().copied().unwrap_or(20), a.get(1).copied().unwrap_or(200));
    let (mut sim, ear) = field(Lie::Litter, 96, 64);
    let mut b = Bodies::default();
    let mut c = Creatures::default();
    let ids: Vec<u64> = (0..n).map(|k| b.place(8 + (k as i64 % 4) * 4, 3 + (k as i64 * 58) / n as i64, 7, Build::villager(k % 2 == 0, 30), &sim.world)).collect();
    c.sense(&sim, &b.list);
    let (mut all, mut worst, mut hear, mut most, mut rooms) = (0.0, (0.0f64, 0), 0.0, 0.0f64, Rooms::default());
    for t in 0..ticks {
        // Half of them walk, and every third second one speaks.
        if t == 5 { for (k, id) in ids.iter().enumerate().filter(|(k, _)| k % 2 == 0) { b.act(*id, Does::WalkTo { goal: [90 * CELL, (3 + (k as i64 * 58) / n as i64) * CELL], speed: mm_s(1_400) }, &mut sim); } }
        b.write_loads(&mut sim.world);
        sim.step();
        b.step(&mut sim);
        let t0 = std::time::Instant::now();
        if t % 60 == 10 { let who = b.list[(t / 60 % n) as usize].clone(); c.say(&who, &fv_speech::Utterance::new(who.id, None, t, fv_speech::Meaning::of(fv_speech::Intent::Ask, fv_speech::Topic::Food), fv_speech::Manner::plain(60)), t); }
        let ev = c.sense(&sim, &b.list);
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        let t0 = std::time::Instant::now();
        let h = hear_in(&sim.world, &mut rooms, ear, &ev, 24);
        std::hint::black_box(&h);
        let took = t0.elapsed().as_secs_f64() * 1e3;
        (hear, most) = (hear + took, most.max(took));
        all += ms;
        if ms > worst.0 { worst = (ms, t) }
    }
    println!("{n} people, half walking on leaves, {ticks} ticks: mean {:.3} ms a tick, dearest {:.2} ms (tick {}); hearing them {:.3}, dearest {most:.2}", all / ticks as f64, worst.0, worst.1, hear / ticks as f64);
}
