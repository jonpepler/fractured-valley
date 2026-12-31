//! One fox hunting by covering ground: a day's metres and hours by what it is doing, and what it caught. `diag_hunt [voles a tile, mg] [WIDTH_CM,CATCH_PC]`
use fv_wildlife::{body::{Food, Intent}, brain::MindBrain, cover::Cover, sim::Sim, species::*, units::*, world::Habitat};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let voles: i64 = a.get(1).map_or(9_600, |v| v.parse().unwrap());
    let c = Cover::parse(a.get(2).map_or("100,60", |v| v)).unwrap();
    for seed in 1..=2 {
        let mut s = Sim::new(seed, 100, 100);
        for t in &mut s.valley.tiles { t.hab = Habitat::Open; t.voles = voles; t.insects = 0; t.rabbits = 0; t.worms = 0; t.veg[5] = 0; }
        let m = s.valley.width_cm() / 2;
        s.place(FOX_I, true, 700, m, m);
        s.sw.cover = Some(c);
        s.close_books();
        let mut b = MindBrain::new().trial("coverground");
        b.adopt(&s);
        for day in 0..8 {
            let (mut cm, mut tk, mut far) = ([0i64; 3], [0i64; 3], 0i64);
            let e0 = s.diag.eaten[FOX_I as usize][2];
            for t in &mut s.valley.tiles { t.voles = voles; }
            s.close_books();
            for _ in 0..DAY {
                s.step(&mut b);
                let Some(f) = s.animals.iter().find(|a| a.sp == FOX_I) else { println!("dead"); return };
                let k = match f.intent { Intent::Forage { food: Food::Voles, .. } => 0, Intent::Walk { .. } => 1, _ => 2 };
                cm[k] += f.moved as i64; tk[k] += 1; far = far.max((f.x - m).abs().max((f.y - m).abs()) as i64);
            }
            let f = &s.animals[0];
            println!("seed {seed} day {day}: hunting {} m {:.1} h, walking {} m {:.1} h, caught {:.1} g, condition {}, gut {} g, up to {} m off, rate {}", cm[0] / 100, tk[0] as f64 / 240.0, cm[1] / 100, tk[1] as f64 / 240.0,
                (s.diag.eaten[FOX_I as usize][2] - e0) as f64 / 1000.0, f.condition(), f.gut.total() / 1000, far / 100, b.minds[0].rate());
        }
    }
}
