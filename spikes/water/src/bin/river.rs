//! Work order 8: a river narrower than a coarse column. Does the coarse
//! level carry it, with and without the derived conveyance?
//!
//! `cargo run --release --bin river [-- --edge] [-- --minutes M] [-- --open-sides]`
//!
//! 409.6 m square of 40 cm ground: a 12 m wide parabolic channel, 1 m deep,
//! running along +y and falling 0.2 %, between banks that rise 5 % toward the
//! sides. 5 m³/s enters the channel at the top edge (booked as inflow); the
//! bottom edge is a free outfall, the other edges walls. Manning's steady
//! depth for it is 0.51 m. The channel sits in the middle of a 25.6 m column,
//! or with `--edge` on the line between two.
//! Each grid: the outflow against the inflow each minute, the water it holds,
//! and the time for the outflow to reach 95 % of the inflow.
//! `--open-sides` (work order 12): the two side edges are free outfalls too,
//! and the outflow is booked per edge (downstream, sides).

use std::time::Instant;
use water::{Grid, Open};

const N: usize = 1_024; // samples, 40 cm
const DS: i64 = 400;
const Q_IN: i64 = 5_000_000_000; // µg/ms (5 m³/s; 1 m³ = 10¹² µg)

fn ground(centre_mm: i64) -> Vec<i64> {
    (0..N * N).map(|k| {
        let (x, y) = ((k % N) as i64 * DS + DS / 2, (k / N) as i64 * DS + DS / 2);
        let d = (x - centre_mm).abs(); // mm from the channel's centre line
        let fall = 10_000_000 - y * 2 / 1_000 * 1_000; // 0.2 %, µm
        let half = 6_000; // mm
        let bank = if d < half { -1_000_000 + (1_000_000i128 * (d as i128 * d as i128) / (half as i128 * half as i128)) as i64 } else { (d - half) * 50 }; // µm
        fall + bank
    }).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let edge = args.iter().any(|a| a == "--edge");
    let sides = args.iter().any(|a| a == "--open-sides");
    let minutes: usize = args.iter().position(|a| a == "--minutes").map(|i| args[i + 1].parse().unwrap()).unwrap_or(40);
    let centre = if edge { 8 * 25_600 } else { 7 * 25_600 + 12_800 };
    let z = ground(centre);
    let t = Instant::now();
    let fine = water::subgrid::Fine::new(&z, N, DS, 4, 4, 35);
    eprintln!("fine derivation {:.1} s", t.elapsed().as_secs_f64());
    let mk = |s: usize, k: usize, kf: usize, floor: bool, derived: bool| -> Grid {
        let n = N / s;
        let mut g = Grid::from_samples(n, n, s, &z, DS * s as i64, k, kf);
        if floor { g = g.with_floor_sills() }
        if derived { let t = fine.tables(&g, &z, N, s, 4); g = g.with_subgrid(t) }
        g.open = Open { y1: true, x0: sides, x1: sides, ..Default::default() };
        g
    };
    let mut runs: Vec<(&str, Grid)> = vec![
        ("1.6 m (reference)", mk(4, 16, 4, false, false)),
        ("25.6 m plain", mk(64, 16, 16, false, false)),
        ("25.6 m + floor sills", mk(64, 16, 16, true, false)),
        ("25.6 m + derived", mk(64, 16, 16, true, true)),
        ("6.4 m plain", mk(16, 16, 16, false, false)),
        ("6.4 m + derived", mk(16, 16, 16, true, true)),
    ];
    println!("## A 12 m river in {} (5 m³/s, 0.2 % fall), {} minutes", if edge { "the line between two 25.6 m columns" } else { "the middle of a 25.6 m column" }, minutes);
    if sides { println!("Side edges open (free outfalls), outflow booked per edge.\n") }
    println!("| grid | outflow / inflow, last 5 min | of it through the sides | downstream edge / inflow, last 5 min | held at the end, m³ | minutes to 95 % of the inflow | books |");
    println!("|---|---|---|---|---|---|---|");
    let mut rows = vec![];
    for (name, g) in runs.iter_mut() {
        // Inflow into the top row's columns over the channel, by their share of its 30 samples.
        let s = N / g.nx;
        let cols: Vec<(usize, i64)> = {
            let mut v: Vec<(usize, i64)> = vec![];
            for x in 0..N { let xm = x as i64 * DS + DS / 2; if (xm - centre).abs() < 6_000 { let c = x / s; if let Some(e) = v.iter_mut().find(|e| e.0 == c) { e.1 += 1 } else { v.push((c, 1)) } } }
            v
        };
        let wsum: i64 = cols.iter().map(|e| e.1).sum();
        let mut hydro = vec![];
        let mut side_out = vec![];
        let mut owed = 0i64;
        for _ in 0..minutes {
            let o = g.books.outflow;
            let mut so = 0i128;
            let mut left = 60_000;
            while left > 0 {
                let dt = g.cfl_ms().min(left);
                owed += Q_IN * dt;
                let mut given = 0;
                for (i, &(c, w)) in cols.iter().enumerate() {
                    let m = if i + 1 == cols.len() { owed - given } else { owed * w / wsum };
                    g.inject(c, m); given += m;
                }
                owed -= given;
                g.step(dt);
                let (nx, ny) = (g.nx, g.ny);
                for j in 0..ny { so += (-g.fx_m[j * (nx + 1)]) as i128 + g.fx_m[j * (nx + 1) + nx] as i128 }
                left -= dt;
            }
            hydro.push((g.books.outflow - o) as f64 / (Q_IN as f64 * 60_000.0));
            side_out.push(so as f64 / (Q_IN as f64 * 60_000.0));
            assert_eq!(g.ledger(), 0);
            assert!(g.first_negative().is_none());
        }
        let last: f64 = hydro[minutes - 5..].iter().sum::<f64>() / 5.0;
        let side: f64 = side_out[minutes - 5..].iter().sum::<f64>() / 5.0;
        let t95 = hydro.iter().position(|&h| h >= 0.95).map(|m| format!("{}", m + 1)).unwrap_or_else(|| "never".into());
        println!("| {} | {:.3} | {:.3} | {:.3} | {:.0} | {} | exact |", name, last, side, last - side, g.total() as f64 / 1e12, t95);
        rows.push((name.to_string(), hydro));
    }
    println!("\nOutflow / inflow per minute:");
    for (n, h) in rows { println!("- {}: {}", n, h.iter().map(|v| format!("{:.2}", v)).collect::<Vec<_>>().join(" ")) }
}
