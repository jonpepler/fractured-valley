//! Food in a stand-in world against its people's needs: per village, the plant patches within a
//! radius by kind, their standing stock and daily growth in season (MJ), the herds near by, and
//! the energy needed (10 MJ a person-day). Also the stand-in's gathering rate per kind (kcal an
//! hour of gathering), for comparison with published return rates.
//! `cargo run --release --example wild_food -- MODE SEED [RADIUS_KM]`
use fv_mind_lab::wild::fixed::dist;
use fv_mind_lab::wild::sim::{Sim, Spec};
use fv_mind_lab::wild::world::{What, BITE_KJ, PLANT_CAP, PLANT_GROW, PLANT_SEASON, TICK};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mode = a.first().cloned().unwrap_or("once+sight+rh0+cons+free+grow+chores".into());
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(1);
    let r_km: i64 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(10);
    let s = Sim::build(&Spec::new(&mode, seed, 1));
    let names = ["greens", "berries", "nuts", "roots"];
    println!("gathering rate while at a patch (one mouthful a {} s tick):", TICK);
    for k in 0..4 { println!("  {:8} {:>6} kJ a mouthful = {:>6} kcal/h; season days {:?}; stock {} mouthfuls, +{}/day in season", names[k], BITE_KJ[k], BITE_KJ[k] as i64 * 3600 / TICK as i64 * 1000 / 4184, PLANT_SEASON[k], PLANT_CAP[k], PLANT_GROW[k]); }
    let mut tot = [0i64; 3];
    for (k, &(hut, _)) in s.w.huts.iter().enumerate() {
        let h = &s.w.places[hut];
        let people = s.home.iter().filter(|&&v| v as usize == k).count() as i64;
        let mut n = [0i64; 4];
        for p in &s.w.places[..s.w.made0] { if let What::Plant(kd) = p.what { if dist((p.x - h.x) as i64, (p.y - h.y) as i64) <= r_km * 1000 { n[kd as usize] += 1; } } }
        let grow = |k: usize| n[k] * PLANT_GROW[k] as i64 * BITE_KJ[k] as i64 / 1000;
        let spring = grow(0) + grow(3); let summer = grow(1) + grow(3); let autumn = grow(2) + grow(3);
        let herds = s.w.herds.iter().filter(|q| dist((q.x - h.x) as i64, (q.y - h.y) as i64) <= r_km * 1000).map(|q| q.n as i64).sum::<i64>();
        println!("village {k}: {people} people need {} MJ/day; within {r_km} km: patches greens {} berries {} nuts {} roots {}; growth MJ/day spring {spring} summer {summer} autumn {autumn}; game {herds} head", people * 10, n[0], n[1], n[2], n[3]);
        tot[0] += people * 10; tot[1] += spring; tot[2] += summer;
    }
    println!("all villages: need {} MJ/day, spring growth {} MJ/day, summer {}", tot[0], tot[1], tot[2]);
}
