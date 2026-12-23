//! Diagnosis (WO26): a few great tits hour by hour. `diag_tit_trace CKPT TO_DAY HOURS ID...`:
//! load CKPT, step to day TO_DAY, then for HOURS print each listed tit's intent, fat, gut, its
//! mother's distance, and the insects and seed (standing, findable) on the tile it is on.
use fv_wildlife::body::{Food, Intent};
use fv_wildlife::brain::MindBrain;
use fv_wildlife::save::load_run;
use fv_wildlife::species::*;
use fv_wildlife::units::*;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b): (_, MindBrain) = load_run(&std::fs::read(&a[1]).unwrap()).unwrap();
    let to: u32 = a[2].parse().unwrap();
    let hours: u32 = a[3].parse().unwrap();
    let ids: Vec<u32> = a[4..].iter().map(|x| x.parse().unwrap()).collect();
    let start_q: u32 = std::env::var("FROM_Q").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let every: u32 = std::env::var("EVERY").ok().and_then(|v| v.parse().ok()).unwrap_or(DAY / 96);
    while s.day() < to || (s.tick - fv_wildlife::sim::EPOCH) % DAY < start_q * DAY / 96 { s.step(&mut b); }
    for h in 0..hours * DAY / 24 / every {
        for _ in 0..every { s.step(&mut b); }
        let _ = h;
        for &id in &ids {
            let Some(i) = s.index_of(id) else { continue };
            let x = &s.animals[i];
            let (tx, ty) = s.valley.tile_of(x.x, x.y);
            let ti = s.valley.idx(tx, ty);
            let t = &s.valley.tiles[ti];
            let fi = findable(t.insects, s.valley.searched_at(ti, 4, s.tick));
            let fs = findable(t.veg[4], s.valley.searched_at(ti, 2, s.tick));
            let md = x.mother.and_then(|m| s.index_of(m)).map(|m| { let mm = &s.animals[m]; (((mm.x - x.x) as i64).pow(2) + ((mm.y - x.y) as i64).pow(2)).isqrt() / 100 }).unwrap_or(-1);
            let it = match x.intent { Intent::Forage { food: Food::Insects, x: fx, y: fy } => format!("F-ins to {}m", (((fx - x.x) as i64).pow(2) + ((fy - x.y) as i64).pow(2)).isqrt() / 100), Intent::Forage { food, .. } => format!("F-{food:?}"), Intent::Walk { x: wx, y: wy } => format!("walk {}m", (((wx - x.x) as i64).pow(2) + ((wy - x.y) as i64).pow(2)).isqrt() / 100), o => format!("{o:?}") };
            let tod = (s.tick - fv_wildlife::sim::EPOCH) % DAY * 96 / DAY;
            let w = b.minds.iter().find(|w| w.id == id).unwrap();
            let mind = format!("eating {:?} cont {:?} sated {} nap {} rate {} why {}", w.eating.map(|e| (e.id, e.available)), w.mind.cont, w.sated, w.mind.napping, w.rate_avg, w.mind.last.why);
            println!("{mind}");
            println!("d{} {:02}:{:02} id {id} age {} {:?} fat {:4} gut {:4} mom {:4}m tile({tx},{ty}) {:?} ins {:6}/{:6} seed {:7}/{:7} | {}", s.day(), tod / 4, tod % 4 * 15, x.age_d(s.tick), x.female, x.fat, x.gut.total(), md, t.hab, t.insects, fi, t.veg[4], fs, it);
        }
    }
}
