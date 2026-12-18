//! The gate's tests at test size (the `gate` binary runs them at full size
//! on 6 seeds; see results/gate.md).
use drainage::{gate::*, ground::*, plan::*, probe::*};
use std::sync::Arc;

fn setup(seed: u64) -> (Arc<Plan>, Ground, i64, i64, i64, i64) {
    let plan = Arc::new(Plan::new(Config::plane(seed)));
    let (sx, sy) = first_continent(&plan);
    let (ci, cj) = coastal_cell(&plan, sx, sy);
    let g = Ground::new(plan.clone());
    (plan, g, sx, sy, ci, cj)
}

#[test]
fn test7_every_land_partition_is_within_the_bound_of_sea() {
    for seed in 1..=3 {
        let (plan, _, sx, sy, _, _) = setup(seed);
        let (land, worst, over) = continent_bound(&plan, sx, sy);
        assert!(land > 0);
        assert_eq!(over, 0, "seed {seed}: {over} land partitions beyond the bound (worst {worst})");
        assert!(worst <= plan.cfg.bound);
    }
}

#[test]
fn test8_drainage_never_rises_at_coarse_levels() {
    let (plan, _, sx, sy, _, _) = setup(1);
    for k in 0..=2 { assert_eq!(monotone_coarse(&plan, sx, sy, k).1, 0, "level {k}") }
}

#[test]
fn test8_drainage_never_rises_from_any_fine_node() {
    let (plan, _, _, _, ci, cj) = setup(2);
    let (n, fails, worst, _) = monotone_fine(&plan, ci * 256 + 64, cj * 256 + 64, ci * 256 + 128, cj * 256 + 128);
    assert_eq!(n, 4096);
    assert_eq!(fails, 0, "worst rise {worst} mm");
}

#[test]
fn test2_water_at_rest_is_the_same_in_every_window() {
    let (_, g, _, _, ci, cj) = setup(1);
    let (rx, ry) = inland_river(&g, ci, cj);
    let (n, d, _, _) = window_shift(&g, rx, ry, 2048);
    assert!(n > 0);
    assert_eq!(d, 0);
}

#[test]
fn test3_no_hollow_spills_beyond_the_margin() {
    let (_, g, _, _, ci, cj) = setup(3);
    let (rx, ry) = inland_river(&g, ci, cj);
    let s = spill_bound(&g, rx, ry, 12_288, 2_048);
    assert_eq!(s.diff, 0);
    assert_eq!(s.over, 0);
    assert!(s.dry.iter().all(|&v| v < 100.0));
}

#[test]
fn test1_the_plan_is_the_same_in_any_order_and_thread_count() {
    use rayon::prelude::*;
    let (_, _, _, _, ci, cj) = setup(1);
    let a = Plan::new(Config::plane(1));
    for k in (0..1024).rev() { a.node(ci * 256 + k % 32, cj * 256 + k / 32); }
    let b = Plan::new(Config::plane(1));
    rayon::ThreadPoolBuilder::new().num_threads(3).build().unwrap().install(|| (0..1024).into_par_iter().for_each(|k| { b.node(ci * 256 + k % 32, cj * 256 + k / 32); }));
    for k in 0..1024 { assert_eq!(a.node(ci * 256 + k % 32, cj * 256 + k / 32), b.node(ci * 256 + k % 32, cj * 256 + k / 32)) }
}

#[test]
fn a_wrapping_world_holds_across_its_seams() {
    let p = Plan::new(Config::wrapped(1, 8));
    let (land, _, over) = continent_bound(&p, 0, 0);
    assert!(land > 0);
    assert_eq!(over, 0);
    for k in 0..=2 { assert_eq!(monotone_coarse(&p, 0, 0, k).1, 0) }
    assert_eq!(monotone_fine(&p, -32, -32, 32, 32).1, 0);
    let per = 8i64 << 10;
    for t in 0..200 { let (i, j) = (t * 7 - 700, t * 13 - 1300); assert_eq!(p.node(i, j), p.node(i + per, j - 3 * per)) }
}

#[test]
fn the_terrain_is_integers_only() {
    for (name, src) in [("plan.rs", include_str!("../src/plan.rs")), ("ground.rs", include_str!("../src/ground.rs")), ("fill.rs", include_str!("../src/fill.rs"))] {
        assert!(!src.contains("f64") && !src.contains("f32"), "{name} uses floating point");
    }
}

#[test]
fn cells_edges_dont_show_as_steps_in_the_relief() {
    // The step between neighbours across a parent's edge over the step within
    // one: 1.6–1.8 when each block of children was its own tilted plane, about
    // 1 when edges don't show. 6.55 km and 1.64 km over the continent, 409.6 m
    // and 102.4 m over a quarter of the coastal cell. (About 1.0 since divides
    // follow the courses; 1.2–1.4 before, with each block's divide on its edge.)
    let (plan, _, sx, sy, ci, cj) = setup(1);
    let part = |n: i64| (0..n * n).map(|t| (ci * n * 2 + t % n, cj * n * 2 + t / n)).collect::<Vec<_>>();
    for (k, r) in [(2, edge_ratio(&plan, 2, &square_cells(&plan, sx, sy, 2))), (3, edge_ratio(&plan, 3, &square_cells(&plan, sx, sy, 3))), (4, edge_ratio(&plan, 4, &part(32))), (5, edge_ratio(&plan, 5, &part(128)))] {
        assert!(r < 1.25, "level {k}: step across cells' edges {r:.2} × the step within");
    }
}

#[test]
fn no_lake_spills_into_lower_land_beside_it() {
    let (plan, _, sx, sy, _, _) = setup(1);
    let (_, lakes, spilling, nodes) = lake_spills_continent(&plan, sx, sy, 1);
    assert!(lakes > 0, "no lakes to check");
    assert_eq!((spilling, nodes), (0, 0), "{spilling} of {lakes} lakes spill");
}
