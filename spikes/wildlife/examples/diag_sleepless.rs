//! What a sleepless animal does: FILE(life-soak scenario) DAY ID... Runs of one intent with the state at their start.
use fv_wildlife::{body::Intent, brain::MindBrain, sim::Sim, units::*};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&a[1]).unwrap();
    let day: u32 = a[2].parse().unwrap();
    let ids: Vec<u32> = a[3..].iter().map(|x| x.parse().unwrap()).collect();
    let mut it = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>());
    let v = it.next().unwrap(); let n = |x: &str| x.parse::<i64>().unwrap();
    let mut s = Sim::new(n(v[3]) as u64, n(v[1]) as i32, n(v[2]) as i32);
    s.sw.open_edge = v[4] == "1"; s.sw.patch_foraging = v[5] == "1";
    let (w, h) = (s.valley.width_cm() as i64, s.valley.height_cm() as i64);
    for l in it { if l[0] == "place" { s.place(n(l[1]) as u8, l[2] == "1", n(l[3]) as u32, (w * n(l[4]) / 1000).min(w - 1) as i32, (h * n(l[5]) / 1000).min(h - 1) as i32); } }
    let mut b = MindBrain::new();
    s.close_books();
    for _ in 0..day * DAY { s.step(&mut b); }
    for id in ids {
        println!("== id {id}"); 
        let (mut last, mut n) = (String::new(), 0);
        let mut s = fv_wildlife::save::load_run(&fv_wildlife::save::save_run(&s, &b)).unwrap(); let mut lines = 0;
        for t in 0..DAY {
            s.0.step(&mut s.1);
            let Some(i) = s.0.index_of(id) else { println!("died"); break };
            let x = &s.0.animals[i]; let w = s.1.minds.iter().find(|w| w.id == id).unwrap();
            let k = match x.intent { Intent::Forage { food, .. } => format!("eat {food:?}"), Intent::Walk { x, y } => format!("walk to {},{}", x / 100, y / 100), o => format!("{o:?}").chars().take(8).collect() };
            if k != last && lines < 45 { lines += 1; let t0 = s.0.valley.tile_at(x.x, x.y);
                println!("  +{n:4} | up {:.1}h | {:5.2}h at {},{} {:?} {k} | fat {} gut {} hunger-short {} | mods arousal {} stress {} nap {} sated {} | avg {} quest {:?} | act {:?} why {:?}", w.awake as f64 / 240., t as f64 / 240., x.x / 100, x.y / 100, t0.hab, x.condition(), x.gut.total() * 1000 / x.species().gut_mg, x.protein_short(), w.mind.mods.arousal, w.mind.mods.stress, w.mind.napping, w.sated, w.rate_avg, w.quest.map(|q| (q.0 / 100, q.1 / 100)), w.mind.cont, format!("{:?}", w.mind.last.why).chars().take(120).collect::<String>());
                n = 0; last = k; }
            n += 1;
        }
    }
}
