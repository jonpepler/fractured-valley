//! The same rain sounds of what it falls on.

use fv_core::substance::{LEAVES, NONE, SOIL};
use fv_sound::event::{How, BANDS};
use fv_sound::{scenes, Ears, Kind};

/// What one shower gives: the surface it was heard to strike, its sound by
/// octave, and how its drops fade.
fn shower(on: &str, mm_h: u32) -> (u8, [f64; BANDS], i64, i64) {
    let (mut sim, _) = scenes::shower(on, mm_h, 60);
    let mut ears = Ears::new();
    let (mut what, mut sum, mut fade, mut um) = (255, [0.0; BANDS], 0, 0);
    for _ in 0..60 {
        sim.step();
        for e in ears.sense(&sim) {
            let How::Drops(d) = &e.how else { continue };
            assert_eq!(e.kind, Kind::Water);
            (what, fade, um) = (e.material, d.fade, d.um);
            for (s, b) in sum.iter_mut().zip(e.bands()) { *s += e.loud() as f64 * b as f64 }
        }
    }
    assert!(sum.iter().sum::<f64>() > 0.0, "rain on {on} is silent");
    (what, sum, fade, um)
}

fn centre(b: &[f64; BANDS]) -> f64 { b.iter().enumerate().map(|(i, v)| i as f64 * v).sum::<f64>() / b.iter().sum::<f64>() }

#[test]
fn rain_rings_on_a_pond_pats_on_soil_and_flaps_on_leaves() {
    let (pond, soil, leaves) = (shower("pond", 20), shower("soil", 20), shower("leaves", 20));
    assert_eq!((pond.0, soil.0, leaves.0), (NONE, SOIL, LEAVES));
    assert!(centre(&pond.1) > centre(&leaves.1) && centre(&leaves.1) > centre(&soil.1), "{:.1} {:.1} {:.1}", centre(&pond.1), centre(&leaves.1), centre(&soil.1));
    assert!(pond.2 < leaves.2 && leaves.2 < soil.2, "bubbles ring longest, soil least");
    assert!(soil.1.iter().sum::<f64>() * 3.0 < leaves.1.iter().sum::<f64>(), "soil is the quietest");
}

/// A downpour's drops are bigger, and so are the bubbles they trap.
#[test]
fn a_downpour_on_a_pond_is_lower_than_a_drizzle() {
    let (light, heavy) = (shower("pond", 4), shower("pond", 80));
    assert!(heavy.3 > light.3);
    assert!(centre(&heavy.1) < centre(&light.1));
}

/// The drops heard hold the water that fell: 55 mg/s on 0.64 m² is 0.3 mm/h
/// of drizzle, 5.5 g/s a 31 mm/h downpour.
#[test]
fn the_drops_add_up_to_the_rain() {
    for ug_a_tick in [2_750i64, 275_000] {
        let How::Drops(d) = fv_sound::drops::patter(SOIL, ug_a_tick, [0; 3]).expect("patters").how else { panic!() };
        let mm = d.um as f64 / 1000.0;
        let g_s = d.touches as f64 * 0.5236e-3 * mm * mm * mm;
        let fell = ug_a_tick as f64 * 20.0 * 1e-6;
        assert!((g_s / fell - 1.0).abs() < 0.05, "{} drops of {mm} mm are {g_s} g/s, not {fell}", d.touches);
    }
}
