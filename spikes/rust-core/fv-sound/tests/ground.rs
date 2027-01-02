//! Ground that gives: one rule for soil, litter, grass, ash, sand and snow.

use fv_core::substance::{table, GRASS, LEAVES, SOIL, STONE, WOOD};
use fv_sound::ground::{ash, sand, snow, tangle, Ground};
use fv_sound::material;
use fv_sound::modes::{Lump, Ring};
use fv_sound::strike::{Fall, Landing, Strike};
use std::rc::Rc;

/// A stick of 84 g, a 5.6 kg log or a 21 kg stone comes down at 4 m/s.
fn drop(what: &str, on: Ground, piece: u64) -> Strike {
    let subs = table();
    let (own, n, fill) = match what { "stick" => (WOOD, [1, 1, 1], 0.15), "log" => (WOOD, [10, 1, 1], 1.0), _ => (STONE, [2, 2, 2], 1.0) };
    let m = material::of(own, &subs, if own == WOOD { 120 } else { 0 });
    let cells: Vec<Lump> = (0..n[0] * n[1] * n[2]).map(|i| Lump { at: [i % n[0], i / n[0] % n[1], i / n[0] / n[1]], fill }).collect();
    let mut l = Landing::new(Rc::new(Ring::of(&cells, &m).unwrap()), &m, &on, Fall { up: [0.03, 0.0, 1.0], speed: 4.0, spin: [0.0; 3], grass: false, rattle: true }, piece, 3 * piece).unwrap();
    l.go(&mut i64::MAX.clone(), 1.0, &mut |_, _, _, _| {});
    l.tell(0, 0).expect("sounds")
}
fn soil(water: i64) -> Ground { Ground::soil(&table(), water) }
fn rings(s: &Strike) -> i64 { s.partials.iter().map(|p| p.pj).sum::<i64>() + s.later.iter().flat_map(|h| h.ring.iter()).sum::<i64>() }
/// Added up over ten throws.
fn ten(what: &str, on: Ground, of: impl Fn(&Strike) -> i64) -> i64 { (0..10).map(|k| of(&drop(what, on, k))).sum() }

/// The wetter the soil, the longer the touch and the less rings.
#[test]
fn wet_soil_is_softer_than_dry() {
    for what in ["stick", "log", "stone"] {
        let touch: Vec<i64> = [50, 150, 225, 300].iter().map(|&w| ten(what, soil(w), |s| s.thump.us as i64)).collect();
        assert!(touch.windows(2).all(|w| w[0] < w[1]), "{what}: {touch:?} µs");
    }
    let log: Vec<i64> = [50, 150, 225].iter().map(|&w| ten("log", soil(w), rings)).collect();
    assert!(log.windows(2).all(|w| w[0] > 2 * w[1]), "the log rings {log:?}");
}

/// What a stick does on wet soil is a thud: low, and mostly the ground's. On
/// dry soil most of it is still the stick stopping.
#[test]
fn a_stick_thuds_on_wet_soil_and_clicks_on_dry() {
    let low = |w| ten("stick", soil(w), |s| s.thump.pj) as f64 / ten("stick", soil(w), |s| rings(s) + s.click.pj) as f64;
    assert!(low(300) > 10.0 && low(50) < 1.0, "thud over click: dry {:.2}, wet {:.2}", low(50), low(300));
    assert!(500_000 / drop("stick", soil(300), 1).thump.us < 300, "a thud, not a click");
}

/// Loose stuff on top deadens everything, and what is dry in it crackles.
#[test]
fn litter_crackles_and_deadens() {
    let (dry, wet) = (soil(150).under(LEAVES, tangle(0.1, 0.0075, 60)), soil(150).under(LEAVES, tangle(0.1, 0.0075, 1_500)));
    assert!(20 * ten("stick", dry, rings) < ten("stick", soil(150), rings));
    assert!(ten("log", dry, |s| s.crunch.pj) > 3 * ten("log", wet, |s| s.crunch.pj));
    assert!(ten("log", soil(150).under(GRASS, ash(0.05, 0)), rings) < ten("log", soil(150), rings));
}

/// The same rule on numbers for grounds the engine will have one day: snow and
/// sand swallow, fresh snow most of all, and nothing gives more than it got.
#[test]
fn snow_and_sand_behave() {
    let on = |p| soil(150).under(SOIL, p);
    let (fresh, packed, beach) = (on(snow(0.3, 100.0)), on(snow(0.3, 450.0)), on(sand(0.3)));
    for what in ["stick", "log", "stone"] {
        let low = |g| ten(what, g, |s| s.click.pj + s.thump.pj);
        let (f, p, b, s) = (low(fresh), low(packed), low(beach), low(soil(150)));
        assert!(f * 5 < p && p < s && b < s, "{what}: fresh {f}, packed {p}, sand {b}, soil {s} pJ");
        assert!(ten(what, fresh, |s| s.contact_us as i64) > 2 * ten(what, packed, |s| s.contact_us as i64), "{what}: fresh snow stops it as fast as packed");
    }
    // A thing dropped in fresh snow stays there.
    assert!((0..10).all(|k| drop("log", fresh, k).later.is_empty()));
}

/// A pack only stiffens as it is squashed, and never past locked.
#[test]
fn packs_stiffen_and_lock() {
    for p in [tangle(0.1, 0.012, 2_000), ash(0.05, 0), snow(0.3, 100.0), sand(0.2)] {
        let f: Vec<f64> = (0..=20).map(|k| p.push(p.deep * k as f64 / 20.0)).collect();
        assert!(f.windows(2).all(|w| w[1] >= w[0]) && f[20].is_finite());
        assert!(p.flat() < p.deep);
    }
}
