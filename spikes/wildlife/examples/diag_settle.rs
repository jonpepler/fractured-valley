//! Where a valley's fields settle with no animals in it: on each 1 January, rabbits and voles in per mille of what the ground could hold, by kind of
//! ground, and what else stands there against day 0. `diag_settle [YEARS] [SIZE]`
use fv_wildlife::{drivers::Grazer, sim::Sim, world::*};
fn main() {
    let a: Vec<i64> = std::env::args().skip(1).map(|x| x.parse().unwrap()).collect();
    let (years, size) = (a.first().copied().unwrap_or(6) as u32, a.get(1).copied().unwrap_or(200) as i32);
    for seed in 1..=3 {
        let mut s = Sim::new(seed, size, size);
        s.close_books();
        let k = rabbit_k(&s.valley.tiles, size, size);
        let ha = (size as f64 * 8.0).powi(2) / 10_000.0;
        for y in 0..=years {
            while s.day() < y * 365 { s.step(&mut Grazer); }
            let t = &s.valley.tiles;
            let share = |f: &dyn Fn(usize) -> bool| { let (n, d) = (0..t.len()).filter(|&i| f(i)).fold((0i64, 0i64), |z, i| (z.0 + t[i].rabbits, z.1 + k[i])); 1000 * n / d.max(1) };
            let by = |want: i64, h: Habitat| share(&|i| k[i] == want && t[i].hab == h);
            let v = |h: Habitat| { let (n, d) = t.iter().filter(|t| t.hab == h).fold((0i64, 0i64), |z, t| (z.0 + t.voles, z.1 + VOLE_K[h as usize])); 1000 * n / d.max(1) };
            let sum = |f: &dyn Fn(&Tile) -> i64| t.iter().map(f).sum::<i64>() / 1_000_000;
            use Habitat::*;
            println!("seed {seed} year {y}: rabbits {:.2}/ha, ‰ of ceiling: edge meadow {} open {} scrub {}, away meadow {} open {}, wood {} | voles {} kg, ‰: meadow {} open {} scrub {} wood {} | grass {} browse {} seed {} worms {} insects {} kg",
                sum(&|t| t.rabbits) as f64 / 0.35 / ha, by(RABBIT_K_EDGE, Meadow), by(RABBIT_K_EDGE, Open), by(RABBIT_K_EDGE, Scrub), by(RABBIT_K_OPEN, Meadow), by(RABBIT_K_OPEN, Open), by(RABBIT_K_WOOD, Wood),
                sum(&|t| t.voles), v(Meadow), v(Open), v(Scrub), v(Wood), sum(&|t| t.veg[0]), sum(&|t| t.veg[1]), sum(&|t| t.veg[4]), sum(&|t| t.worms), sum(&|t| t.insects));
        }
    }
    // How long day 0 shows: the first year beside the sixth, by day of the year.
    for seed in 1..=2 {
        let mut s = Sim::new(seed, size, size);
        s.close_books();
        let mut first = vec![];
        for y in [0u32, 5] { for d in [0u32, 1, 2, 7, 30, 60, 90, 120, 180, 270] {
            while s.day() < y * 365 + d { s.step(&mut Grazer); }
            let sum = |f: &dyn Fn(&Tile) -> i64| s.valley.tiles.iter().map(f).sum::<i64>() / 1_000_000;
            let now = [sum(&|t| t.rabbits), sum(&|t| t.voles), sum(&|t| t.insects), sum(&|t| t.veg[0]), sum(&|t| t.veg[1]), sum(&|t| t.veg[3]), sum(&|t| t.veg[4]), sum(&|t| t.veg[5])];
            if y == 0 { first.push((d, now)); } else { let f = first.iter().find(|f| f.0 == d).unwrap().1; println!("seed {seed} day {d}: kg, first year / sixth: rabbits {}/{} voles {}/{} insects {}/{} grass {}/{} browse {}/{} bark {}/{} seed {}/{} fruit {}/{}",
                f[0], now[0], f[1], now[1], f[2], now[2], f[3], now[3], f[4], now[4], f[5], now[5], f[6], now[6], f[7], now[7]); }
        } }
    }
}
