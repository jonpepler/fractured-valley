//! What mind-lab's villagers say to each other, day by day, and how far apart they
//! stand: to find a scene to film. `who_speaks SEED DAYS`
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM};
use fv_mind_lab::wild::world::TICK;

fn main() {
    let a: Vec<u64> = std::env::args().skip(1).filter_map(|x| x.parse().ok()).collect();
    let (seed, days) = (a.first().copied().unwrap_or(1), a.get(1).copied().unwrap_or(5));
    let mut s = Sim::build(&Spec::new(&expand_mode(&format!("{GAME_ARM}+small+v1+p6+w0")), seed, days as u32));
    let order: Vec<usize> = (0..s.folk.len()).collect();
    let mut kinds = std::collections::BTreeMap::new();
    for _ in 0..days * 86_400 / TICK {
        s.step(1, &order);
        let said = fv_sound::minds::said(&s.w);
        for u in &said {
            let (b, w) = (&s.w.bodies[u.by], &s.w);
            let to = w.bodies.iter().position(|o| o.face == u.to && u.to != 0);
            let far = to.map(|j| (((w.bodies[j].x - b.x).pow(2) + (w.bodies[j].y - b.y).pow(2)) as f64).sqrt());
            let said = fv_sound::minds::utterance(&s, u, 0, |i| Some(i as u64), |_| 0).expect("everyone has a body here");
            let name = said.what.plain();
            *kinds.entry(name.clone()).or_insert(0) += 1;
            let near = w.bodies.iter().filter(|o| o.alive && (o.x - b.x).abs() <= 20 && (o.y - b.y).abs() <= 20).count();
            println!("near {near} day {} {:02}:{:02} body {} {:?} says {name} to {to:?} at {far:?} m, {:?}; {:?}", w.t / 86_400, w.t / 3600 % 24, w.t / 60 % 60, u.by, b.act, said.how, w.age(u.by) / 365);
        }
    }
    eprintln!("{kinds:?}");
}
