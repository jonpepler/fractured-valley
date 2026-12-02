//! Habits S3, stage A: a look at the passive rhythms in one valley (means by part of the day).
//! `cargo run --release --example rhythms_look -- <seed> <people> <days> <mode>`
use fv_mind_lab::people::api;
use fv_mind_lab::village::runs::{run_with, Setup};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(1);
    let n: usize = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(20);
    let days: u32 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(5);
    let mode = a.get(4).cloned().unwrap_or("s5+once+sight+rh".into());
    let mut s = Setup::new(seed, n, days); s.apply_mode(&mode);
    // Per part of the day: (samples, cold, lonely, dirty, at camp, fruit servings).
    let mut acc = [[0f64; 6]; 6];
    let (rec, _) = run_with(&s, 1, None, &mut |v, _| {
        let w = &v.w;
        let t = api::tod_of(w.light());
        let Some(r) = w.rhythms.as_ref() else { return };
        let camp = w.thing(fv_mind_lab::people::world::CAMP);
        let fruit: i32 = w.village.as_ref().unwrap().bushes.iter().map(|b| b.servings).sum();
        for i in 0..w.people.len() {
            let b = r.body(i); let q = &w.people[i];
            let x = &mut acc[t];
            x[0] += 1.0; x[1] += b[0] as f64; x[2] += b[1] as f64; x[3] += b[2] as f64; x[4] += (fv_mind_lab::people::world::d2(q.x, q.y, camp.x, camp.y) <= 25) as i32 as f64; x[5] += fruit as f64 / w.people.len() as f64;
        }
    });
    println!("part of day | samples | cold | lonely | dirty | at camp | fruit servings (all bushes)");
    for (t, x) in acc.iter().enumerate() { if x[0] > 0.0 { println!("{} | {} | {:.0} | {:.0} | {:.0} | {:.2} | {:.1}", api::TOD_NAMES[t], x[0], x[1] / x[0], x[2] / x[0], x[3] / x[0], x[4] / x[0], x[5] / x[0]); } }
    let meals: u32 = rec.day.iter().map(|d| d.meals).sum(); let drinks: u32 = rec.day.iter().map(|d| d.drinks).sum(); let gossip: u32 = rec.day.iter().map(|d| d.gossip).sum();
    println!("meals {meals} drinks {drinks} gossip {gossip}");
}
