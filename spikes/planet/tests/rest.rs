//! The pressure-gradient force is hydrostatically consistent: an isothermal
//! atmosphere at rest, in hydrostatic balance over the planet's real
//! terrain, feels (almost) no force in either layer. What's left is the
//! discretisation's: Δps / mean(ps) for ∇ ln ps.
use planet::*;

#[test]
fn rest_over_terrain_stays_at_rest() {
    let mut p = Planet::new(Params::new(7));
    let n = p.f.n;
    let t = 280_000i64;
    for c in 0..n * n {
        let ps = (95_000_000.0 * (-9.81 * p.f.zs[c] as f64 / (287.0 * 280.0)).exp()) as i64;
        p.s.m1[c] = ps / 2;
        p.s.m2[c] = ps - ps / 2;
    }
    let d = Diag { t1: vec![t; n * n], t2: vec![t; n * n], ts: vec![t; n * n] };
    let (mut worst, mut worst_z) = (0i64, 0i64);
    for c in 0..n * n {
        let (i, j) = (c % n, c / n);
        for a in [j * n + (i + n - 1) % n, ((j + n - 1) % n) * n + i] {
            let (a1, a2) = pgf(&p.f, &p.s, &d, a, c);
            let z = (p.f.zs[c] - p.f.zs[a]).abs() * 11_226; // g Δz / dx × DT, µm/s
            worst = worst.max(a1.abs()).max(a2.abs());
            worst_z = worst_z.max(z);
        }
    }
    eprintln!("largest residual {worst} µm/s per tick against a terrain term up to {worst_z}");
    // a residual of < 1 % of the terrain term, and < 1 mm/s per tick
    assert!(worst * 100 < worst_z && worst < 1_000, "{worst} vs {worst_z}");
}
