//! The wind a body's heat loss feels (`world::body_wind`): the 10 m mean wind, no gust, at the
//! body's height over grass (FAO-56), with the exposure of Taylor and Lee (1984) on tops.
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec};
use fv_mind_lab::wild::world::{body_wind, TOP_MAX, WIND_LIE, WIND_STAND};

/// FAO-56's grass reference, h = 0.12 m: d = 2/3 h, z0 = 0.123 h (ch. 2, eq. 4).
const H: f64 = 0.12;
const D: f64 = 2.0 / 3.0 * H;
const Z0: f64 = 0.123 * H;
/// FAO-56's log profile over that grass: u(z)/u(10 m).
fn log_profile(z: f64) -> f64 { ((z - D) / Z0).ln() / ((10.0 - D) / Z0).ln() }

#[test]
fn factors_are_the_log_profile() {
    assert_eq!(WIND_STAND, (log_profile(1.0) * 1000.0).round() as i32);
    assert!((D - 0.08).abs() < 1e-9 && (Z0 - 0.01476).abs() < 1e-9);
    // Lying: the roughness sublayer's top, 3 h, not the body's 0.25 m (where the log law gives 0.375).
    assert_eq!(WIND_LIE, (log_profile(3.0 * H) * 1000.0).round() as i32);
    assert_eq!((log_profile(0.25) * 1000.0).round() as i32, 375);
    // FAO-56 eq. 47 at 2 m: 4.87 / ln(67.8 × 10 - 5.42) = 0.748 of the 10 m wind.
    assert!((log_profile(2.0) - 4.87 / (67.8f64 * 10.0 - 5.42).ln()).abs() < 0.002);
    // 28.3 m/s at 10 m: 17.9 m/s on a standing body, 12.7 lying.
    assert_eq!(body_wind(283, false), 179);
    assert_eq!(body_wind(283, true), 127);
}

#[test]
fn on_body_is_the_mean_at_height() {
    let s = Sim::build(&Spec::new(&expand_mode("T3-base13t"), 1, 1));
    for i in 0..s.w.bodies.len().min(40) {
        let b = &s.w.bodies[i];
        let p = s.w.terrain.patch_of(b.x, b.y);
        let lying = b.asleep || b.posture == fv_mind_lab::wild::sense::Posture::Lying;
        assert_eq!(s.w.wind_on_body(i, p), body_wind(s.w.wind_mean_at(p), lying));
        assert!(s.w.wind_on_body(i, p) <= s.w.wind_at(p, 0));
    }
    // Exposure: open ground ×1.0, a top at most ×1.6 (1.2 per mille a metre), a hollow as `wind_at`.
    let (tr, wind) = (&s.w.terrain, s.w.weather.wind);
    let mut tops = 0;
    for p in 0..tr.expo.len() {
        let (e, h) = (tr.expo[p] as i32, tr.hollow[p] as i32);
        let m = s.w.wind_mean_at(p);
        assert!(m <= wind * TOP_MAX / 1000);
        if e > 0 { tops += 1; assert_eq!(m, wind * (1000 + e * 6 / 5 - h * 4).clamp(300, TOP_MAX) / 1000); }
        if e == 0 && h == 0 { assert_eq!(m, wind, "open ground is ×1.0"); }
        if e <= 0 { assert_eq!(m, wind * (1000 + e * 6 - h * 4).clamp(300, TOP_MAX) / 1000, "below the surroundings, as `wind_at` without the gust"); }
    }
    assert!(tops > 0);
}
