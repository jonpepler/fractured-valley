//! Voles per hectare by habitat in saved runs: CKPT...
use fv_wildlife::save::load_run;
fn main() {
    println!("voles/ha (7.5 g dry each)   day  meadow rough scrub wood | rough grass within 300 m of a fox, and beyond | rough grass tiles by share of capacity: <20%, 20-40, 40-60, 60-80, >80");
    for p in std::env::args().skip(1) {
        let (s, _) = load_run(&std::fs::read(&p).unwrap()).expect("ckpt");
        let (mut mg, mut n) = ([0i64; 5], [0i64; 5]); let mut near = [(0i64, 0i64); 2]; let mut sh = [0i64; 5];
        for (i, t) in s.valley.tiles.iter().enumerate() {
            let h = t.hab as usize; mg[h] += t.voles; n[h] += 1;
            if h == 2 { let (x, y) = ((i as i64 % s.valley.w as i64) * 800 + 400, (i as i64 / s.valley.w as i64) * 800 + 400);
                let k = !s.animals.iter().any(|a| a.sp == 2 && (a.x as i64 - x).pow(2) + (a.y as i64 - y).pow(2) < 30_000i64.pow(2)) as usize; near[k].0 += t.voles; near[k].1 += 1;
                sh[((t.voles * 5 / fv_wildlife::world::VOLE_K[2]).min(4)) as usize] += 1; }
        }
        let ha = |m: i64, k: i64| if k == 0 { 0 } else { m * 10_000 / (7_500 * 64 * k) };
        println!("{:40} {:4}  {:4} {:4} {:4} {:4} | {:4} {:4} | {:?}", p.split('/').rev().take(2).collect::<Vec<_>>().join(" "), s.day(), ha(mg[1], n[1]), ha(mg[2], n[2]), ha(mg[3], n[3]), ha(mg[4], n[4]), ha(near[0].0, near[0].1), ha(near[1].0, near[1].1), sh.map(|x| x * 100 / n[2]));
    }
}
