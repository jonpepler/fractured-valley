//! The light sweep (plan B, design note §3.3) against the per-cell march,
//! and the sweep's own invariants. The gate against the engine's field is
//! `examples/light_check.rs` (it runs the engine's radiation, too slow here).

use fv_core::substance::*;
use fv_core::world::World;
use fv_plants::calendar::{self, Beam, ONE};
use fv_plants::light::{self, scenes, Model, Optic};

fn cells_of(w: &World, sub: u8) -> Vec<[usize; 3]> {
    let mut v = Vec::new();
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx { if w.get(x, y, z).substance == sub { v.push([x, y, z]) } } } }
    v
}

/// (median |rel. error| over cells with ≥5 % of the brightest, total's rel. error).
fn compare(a: &[i64], b: &[i64]) -> (f64, f64) {
    let top = *b.iter().max().unwrap() as f64;
    let mut e: Vec<f64> = a.iter().zip(b).filter(|(_, &r)| r as f64 >= top * 0.05).map(|(&x, &r)| ((x - r) as f64 / r as f64).abs()).collect();
    e.sort_by(|x, y| x.partial_cmp(y).unwrap());
    let (ta, tb): (i64, i64) = (a.iter().sum(), b.iter().sum());
    (e[e.len() / 2], (ta - tb) as f64 / tb as f64)
}

#[test]
fn the_sweep_matches_the_march_on_a_lone_crown() {
    let w = scenes::lone_crown(24, 32, 300);
    let beams = calendar::beams(172);
    let ps = cells_of(&w, LEAVES);
    let f = light::sweep_march(&w, &beams);
    let a: Vec<i64> = ps.iter().map(|&p| f.at(p)).collect();
    let b: Vec<i64> = ps.iter().map(|&p| light::absorbed_j(&w, p, &beams)).collect();
    let (median, total) = compare(&a, &b);
    eprintln!("lone crown, 30 % leaves: median {:.1} %, total {:+.1} %", median * 100.0, total * 100.0);
    assert!(median < 0.05, "median per-cell difference {median}");
    assert!(total.abs() < 0.03, "total difference {total}");
}

#[test]
fn the_sweep_matches_the_march_under_a_crown_and_by_a_wall() {
    let beams = calendar::beams(172);
    for (name, w) in [("grass under a crown", scenes::grass_under_crown(24, 32, 300)), ("north wall", scenes::north_wall(24, 32, 8))] {
        let ps = cells_of(&w, GRASS);
        let f = light::sweep_march(&w, &beams);
        let a: Vec<i64> = ps.iter().map(|&p| f.at(p)).collect();
        let b: Vec<i64> = ps.iter().map(|&p| light::absorbed_j(&w, p, &beams)).collect();
        let (median, total) = compare(&a, &b);
        eprintln!("{name}: median {:.1} %, total {:+.1} %", median * 100.0, total * 100.0);
        assert!(median < 0.12, "{name}: median per-cell difference {median}");
        assert!(total.abs() < 0.12, "{name}: total difference {total}");
    }
}

#[test]
fn a_uniform_grass_layer_absorbs_what_beer_lambert_says() {
    // The engine-calibrated model conserves energy: a horizontal slab of
    // optical depth τ takes 1 − e^(−τ/sin h) of the light on the horizontal.
    let w = scenes::ground(16, 16, 16, 3, 1);
    let to_sun = calendar::sun_dir(172, 0);
    let j = 1_000_000_000i64;
    let o = Optic::of(&w, Model { recapture_mm: 0, sun_weighted: false, ..Model::ENGINE });
    let f = light::sweep_optic(&o, &[Beam { dir: to_sun, j_per_m2: j }]);
    let c = w.get(8, 8, 3);
    let tau = light::kappa(c, &w.subs) as f64 / ONE as f64 * CELL_MM as f64 / 1_000.0;
    let n = calendar::isqrt(to_sun.iter().map(|v| v * v).sum()) as f64;
    let sin_h = to_sun[2] as f64 / n;
    let ab = light::absorptance_permille(&w.subs[GRASS as usize]) as f64 / 1_000.0;
    let face = (CELL_MM * CELL_MM) as f64 / 1e6;
    let want = j as f64 * face * sin_h * (1.0 - (-tau / sin_h).exp()) * ab;
    let got = f.at([8, 8, 3]) as f64;
    eprintln!("slab cell: {got:.0} J, Beer–Lambert {want:.0} J");
    assert!((got / want - 1.0).abs() < 0.01, "{got} vs {want}");
}

#[test]
fn the_sweep_is_deterministic_and_lights_only_matter() {
    let w = scenes::lone_crown(24, 32, 1000);
    let beams = calendar::beams(100);
    let (a, b) = (light::sweep(&w, &beams), light::sweep(&w, &beams));
    assert_eq!(a.j, b.j);
    for (p, e) in a.nonzero() {
        assert!(e > 0);
        assert_ne!(w.get(p[0], p[1], p[2]).substance, NONE);
    }
    // Leaves at the crown's top get more than its bottom.
    let ps = cells_of(&w, LEAVES);
    let top = ps.iter().filter(|p| p[2] >= 29).map(|&p| a.at(p)).sum::<i64>() / ps.iter().filter(|p| p[2] >= 29).count().max(1) as i64;
    let low = ps.iter().filter(|p| p[2] <= 19).map(|&p| a.at(p)).sum::<i64>() / ps.iter().filter(|p| p[2] <= 19).count().max(1) as i64;
    assert!(top > 3 * low, "top {top} low {low}");
}

#[test]
fn plan_a_fast_path_gives_the_same_bits_as_the_reference() {
    // `engine_absorbed` measures in a cheaper copy of the world (clear-air
    // bricks dropped, the surroundings' and sky's heat off); the visible
    // light every cell absorbs must not change at all.
    let all = calendar::beams(172);
    let beams: Vec<Beam> = [0, all.len() / 2, all.len() - 1].iter().map(|&k| all[k]).collect();
    let scenes: [(&str, World, u8); 3] = [
        ("lone crown", scenes::lone_crown(24, 40, 300), LEAVES),
        ("grass under a crown", scenes::grass_under_crown(24, 40, 300), GRASS),
        ("north wall", scenes::north_wall(24, 24, 8), GRASS),
    ];
    for (name, w, sub) in scenes {
        let ps = cells_of(&w, sub);
        let sim = fv_core::sim::Sim::new(w, fv_core::rad::Sky::afternoon());
        let a = light::engine_absorbed_reference(&sim, &ps, &beams, 2);
        let b = light::engine_absorbed(&sim, &ps, &beams, 2);
        assert!(a.iter().any(|&v| v > 0), "{name}: lit");
        assert_eq!(a, b, "{name}");
    }
}
