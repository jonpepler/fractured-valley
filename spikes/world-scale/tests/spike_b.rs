//! Spike B: the Appendix C matrix as assertions. Every scene runs against a
//! uniform 10 cm reference; `cargo run --release --bin spikeb` prints the
//! same runs as tables (results/spikeb.md).
use world_scale::levels::*;
use world_scale::spikeb::*;

fn exact(r: &Row) {
    assert_eq!((r.mass_gap, r.energy_gap), (0, 0), "{}: books", r.name);
    assert!(r.min >= 0, "{}: negative cell {}", r.name, r.min);
}

#[test]
fn flow_keeps_every_cell_under_its_content() {
    let (f, c) = courant_bound(AMP, PERIOD);
    // Advection plus diffusion (6/16 fine, 6/64 + 6·2/80 coarse) stays under 1.
    assert!(f * 16 + 6 * (1 << 20) < 16 << 20, "fine {f}");
    assert!(c * 80 + 19 * (1 << 20) < 80 << 20, "coarse {c}");
}

#[test]
fn prolong_sums_exactly_and_stays_nonnegative() {
    for (p, m, pl) in [(0, 0, 5_000_000), (63, 0, 1_000_000_000), (1_000_000, 999_999, 0), (12_345_677, 3, 9_999_999_999)] {
        for mode in [Remainder::Fair, Remainder::IndexOrder] {
            let k = prolong(p, [(Some(m), Some(pl)), (Some(pl), Some(m)), (None, Some(pl))], [4, 8, 12], 1, mode);
            assert_eq!(k.iter().sum::<i64>(), p);
            assert!(k.iter().all(|&v| v >= 0));
        }
    }
}

#[test]
fn row1_refine_coarsen_cycles_exact_and_unbiased() {
    let c = cycles(100);
    assert_eq!(c.worst_total_gap, 0);
    assert_eq!(c.coarse_changed, 0, "coarse level must survive every refine/coarsen");
    assert_eq!(c.hash_after_1, c.hash_after_n, "one cycle and 100 cycles must agree");
    for a in 0..3 { assert!(c.moment_fair[a].abs() < 0.5, "fair remainder biased on axis {a}: {:?}", c.moment_fair) }
    assert!(c.moment_index[2] < -10.0, "index order should show its −z bias: {:?}", c.moment_index);
}

#[test]
fn row2_soot_through_the_edge() {
    let rows = soot_rows();
    let (amr, noreflux, coarse) = (&rows[1], &rows[2], &rows[3]);
    exact(amr);
    for f in [HEAT, O2, SOOT] { assert_eq!(amr.field_gap[f], 0, "{}", FIELD[f]) }
    assert!(noreflux.field_gap[SOOT] > 0, "without the register soot should leak (it crossed the edge)");
    assert!(amr.soot.l1_ppm < 100_000 && amr.soot.l1_ppm * 3 < coarse.soot.l1_ppm, "plume error {:?} vs coarse {:?}", amr.soot, coarse.soot);
    assert!(amr.cell_steps * 2 <= rows[0].cell_steps + 1_000_000);
}

#[test]
fn row3_heat_diffusion_across_the_edge() {
    let rows = heat_rows();
    let (amr, noreflux, coarse) = (&rows[1], &rows[2], &rows[3]);
    exact(amr);
    assert_eq!(amr.field_gap[HEAT], 0);
    assert!(noreflux.field_gap[HEAT] > 0);
    assert!(amr.temp.0 < 1_500 && amr.temp.0 * 4 < coarse.temp.0, "{:?} vs {:?}", amr.temp, coarse.temp);
}

#[test]
fn row4_fire_front_crosses_the_edge() {
    let rows = fire_rows();
    let (fixed_patch, noreflux, adaptive, coarse) = (&rows[1], &rows[2], &rows[3], &rows[4]);
    for r in [fixed_patch, adaptive] {
        exact(r);
        assert_eq!(r.ign.lit, r.ign.lit_ref, "{}: every cell the reference lights must light", r.name);
        assert!(r.ign.mean_delay.abs() <= 3.0, "{}: {:?}", r.name, r.ign);
    }
    assert!(noreflux.mass_gap > 0 && noreflux.energy_gap > 0);
    assert!(rows[0].ign.lit_ref > 0);
    assert_eq!(coarse.ign.lit, 0, "at 40 cm the averaged temperature never reaches ignition (threshold erased)");
}

/// The declared envelope for a region left coarse while a fire reaches it,
/// then refined: books exact; every cell the continuously fine run lights is
/// lit, on average within 2 coarse steps (0.4 s) and each within 12 (2.4 s);
/// 10 s after re-entry the soot field is within 20 % (L1, at 40 cm) and the
/// mean temperature within 15 K.
#[test]
fn row5_reactivated_region_within_declared_envelope() {
    let (at_reentry, end) = reactivation();
    exact(&at_reentry);
    exact(&end);
    assert_eq!(end.ign.lit, end.ign.lit_ref);
    assert!(end.ign.mean_delay.abs() <= 2.0 && end.ign.min_delay >= -12 && end.ign.max_delay <= 12, "{:?}", end.ign);
    assert!(end.soot.l1_ppm <= 200_000, "{:?}", end.soot);
    assert!(end.temp.1 <= 15_000, "{:?}", end.temp);
}

#[test]
fn row6_regrid_while_plume_moves() {
    let (rows, deterministic) = regrid_rows();
    assert!(deterministic);
    for r in &rows {
        exact(r);
        for f in [HEAT, O2, SOOT] { assert_eq!(r.field_gap[f], 0, "{}: {}", r.name, FIELD[f]) }
    }
    for r in &rows[1..4] {
        assert!(r.regrids > 10, "{}: the patch should move", r.name);
        assert!(r.soot.l1_ppm <= 100, "{}: {:?}", r.name, r.soot);
        assert!(r.cell_steps * 10 < rows[0].cell_steps * 7, "{}", r.name);
    }
}

#[test]
fn row7_traversal_and_partition_orders_agree() {
    let o = order_hashes(60);
    for (n, h) in &o { assert_eq!(h, &o[0].1, "{n}") }
}

#[test]
fn a5_books_exact_in_every_variant() {
    for r in a5_rows() { exact(&r) }
}
