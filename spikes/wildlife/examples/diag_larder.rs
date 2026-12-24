//! Where the foxes' prey is and where they hunt: CKPT DAYS. Each day at noon: each parent's tile, what it hunts, and
//! the pay (mg dry an hour) of hunting voles or rabbits on the best tiles at rising distances from it.
use fv_wildlife::{body::Intent, save::load_run, sim::{rabbit_ppm, vole_refuge}, species::*, units::*, world::RABBIT_MG};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (mut s, mut b) = load_run(&std::fs::read(&a[1]).unwrap()).expect("ckpt");
    let vole = |t: &fv_wildlife::world::Tile| { let r = (t.voles - vole_refuge(t)).max(0); 1000 * intake_pm(FOX_I, 3, r) / 1000 * 240 / 1000 };
    let rab = |t: &fv_wildlife::world::Tile| rabbit_ppm(t.rabbits) * RABBIT_MG / 1_000_000 * 240 / 1000;
    for _ in 0..a[2].parse::<u32>().unwrap() {
        for h in [22u32, 2] { while (s.tick - fv_wildlife::sim::EPOCH) % DAY / 240 != h { s.step(&mut b); }
        for x in s.animals.iter().filter(|x| x.sp == FOX_I && x.mother.is_none()) {
            let here = s.valley.tile_at(x.x, x.y);
            let what = match x.intent { Intent::Forage { food, .. } => format!("{food:?}"), o => format!("{o:?}").chars().take(12).collect() };
            let mut far = String::new();
            for r in [5_000i64, 15_000, 30_000, 60_000, 120_000] {
                let (mut v, mut q) = (vec![], vec![]);
                for (k, t) in s.valley.tiles.iter().enumerate() { let (tx, ty) = ((k as i64 % s.valley.w as i64) * 800 + 400, (k as i64 / s.valley.w as i64) * 800 + 400);
                    if (tx - x.x as i64).pow(2) + (ty - x.y as i64).pow(2) <= r * r { v.push(vole(t)); q.push(rab(t)); } }
                v.sort(); q.sort(); let n = v.len();
                far += &format!(" | {} m: {}/{} ({}/{})", r / 100, v[n - 1], q[n - 1], v[n * 9 / 10], q[n * 9 / 10]);
            }
            println!("d{} {h}h fox {} fat {} on {:?} {what}: here {}/{} g/h{far}", s.day(), x.id, x.condition(), here.hab, vole(here), rab(here));
        } }
    }
}
