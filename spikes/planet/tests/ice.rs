//! Sea ice (WO18) only changes how the surface temperature is read from the
//! sea's heat store: the store itself, and so the books, are untouched.
use planet::*;

/// The sea's temperature curve is monotonic in the heat store, continuous
/// at freezing, steep below it (a thin ice skin), never negative, and
/// surface_h inverts it to within a millikelvin's worth of heat.
#[test]
fn ice_curve_is_monotonic_and_inverts() {
    let mut last = i64::MIN;
    let lo = HS_FREEZE - L_ICE - C_ICE / 1000 * 200_000; // 200 K below freezing on the ice curve
    let hi = C_SEA / 1000 * 330_000;
    let step = (hi - lo) / 20_000;
    let mut h = lo;
    while h < hi {
        let t = surface_t(h, false);
        assert!(t >= last, "not monotonic at {h}");
        assert!(t > 0);
        let melting = h < HS_FREEZE && h >= HS_FREEZE - L_ICE;
        if t > 150_000 && !melting {
            let back = surface_h(t, false);
            let per_mk = if t >= T_FREEZE { C_SEA } else { C_ICE } / 1000;
            assert!((back - h).abs() <= per_mk, "inverse at {h}: {back}");
        }
        last = t;
        h += step;
    }
    assert_eq!(surface_t(HS_FREEZE, false), T_FREEZE);
    // melting: the whole latent heat of the ice at one temperature
    assert_eq!(surface_t(HS_FREEZE - 1, false), T_FREEZE - 1);
    assert_eq!(surface_t(HS_FREEZE - L_ICE, false), T_FREEZE - 1);
    // below it, the ice skin cools a degree per C_ICE of heat
    assert_eq!(surface_t(HS_FREEZE - L_ICE - C_ICE, false), T_FREEZE - 1 - 1000);
    // land is unchanged
    assert_eq!(surface_t(C_LAND / 1000 * 250_000, true), 250_000);
}

/// Over a year at 105 km, the sea's heat store moves only by the surface
/// fluxes: the books stay exact every day, polar sea freezes, and no store
/// goes negative. (tests/books.rs checks every tick.)
#[test]
fn polar_sea_freezes_with_exact_books() {
    let mut p = Planet::new(Params::new(7));
    let (e0, w0) = (p.energy(), p.water());
    let mut coldest_sea = i64::MAX;
    for _ in 0..365 {
        for _ in 0..p.tpd() { p.step() }
        assert_eq!(p.energy() - e0, p.sun_total - p.olr_total);
        assert_eq!(p.water(), w0);
        assert_eq!(p.first_impossible(), None);
        let d = p.temps();
        for c in 0..d.ts.len() { if !p.f.land[c] { coldest_sea = coldest_sea.min(d.ts[c]) } }
    }
    eprintln!("coldest sea surface over the year: {:.1} °C", (coldest_sea - 273_150) as f64 / 1000.0);
    assert!(coldest_sea < T_FREEZE - 10_000, "polar sea should freeze well below −1.8 °C");
}
