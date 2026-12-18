//! The vapour emissivity curve (WO18b): a whole-number log2 that is exact
//! at powers of two and close between them, and an emissivity that rises
//! by the same step per doubling of the vapour path and never passes its cap.
use planet::*;

#[test]
fn log2_is_exact_at_powers_and_close_between() {
    for k in 11..42 {
        assert_eq!(log2_fx(1i64 << k), 1024 * k);
    }
    for x in (2_048i64..1 << 40).step_by(7_919_017) {
        let err = (x as f64).log2() - log2_fx(x) as f64 / 1024.0;
        assert!((0.0..0.088).contains(&err), "x {x}: err {err}");
    }
}

#[test]
fn emissivity_rises_by_a_per_doubling_and_is_capped() {
    assert_eq!(eps_vapour(EPS1, 0, EPS_A1, 960), EPS1);
    // (q + Q0) doubling from Q0 to 2 Q0, then to 4 Q0
    assert_eq!(eps_vapour(EPS1, Q0, EPS_A1, 960), EPS1 + EPS_A1);
    assert_eq!(eps_vapour(EPS1, 3 * Q0, EPS_A1, 960), EPS1 + 2 * EPS_A1);
    let mut last = 0;
    for q in (0..60_000_000).step_by(100_003) {
        let e = eps_vapour(EPS2, q, EPS_A2, 900);
        assert!(e >= last && e <= 900);
        last = e;
    }
    assert_eq!(eps_vapour(EPS1, 1_000_000_000, EPS_A1, 960), 960);
}
