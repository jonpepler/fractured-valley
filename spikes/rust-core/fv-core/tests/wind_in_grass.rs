//! Blades shelter each other from the wind: the drag of grass
//! against the curve measured in a hay meadow (Wohlfahrt & Cernusca 2002,
//! Boundary-Layer Meteorol. 103:391, eq. 8 with appendix A's constants).
use fv_core::flow::{foliage_drag, FOLIAGE_DRAG};

/// Their effective drag coefficient at `a` m² of plant (one side) per m³.
fn measured(a: f64) -> f64 { 0.452 * (-a / 4.809).exp() + 1.876 * (-a / 0.149).exp() + 0.065 }

#[test]
fn the_drag_of_leaves_follows_the_measured_meadow() {
    // Over the densities they measured, 1 to 40 m²/m³.
    for a in 10..=400 {
        let a = a as f64 / 10.0;
        let (ours, theirs) = (foliage_drag((a * 1_000.0) as i64) as f64 / 1_000.0, a * measured(a));
        assert!((ours / theirs - 1.0).abs() < 0.04, "{a} m²/m³: {ours} against {theirs}");
    }
    assert_eq!(foliage_drag(0), 0);
    assert!(FOLIAGE_DRAG.windows(2).all(|p| p[0].0 < p[1].0 && p[0].1 < p[1].1), "more leaf never drags less");
    // Past their thickest layer it goes on at their last coefficient.
    assert_eq!(foliage_drag(60_000) - foliage_drag(50_000), 650);
}
