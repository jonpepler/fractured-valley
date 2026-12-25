//! A roe deer whose browse gives out goes to the good browse it can see from there: thin browse pays less than it has been
//! getting (`brain::avg_ticks`). On an average over a day only, it stayed on thin browse with full bushes 45 m away till it
//! starved. (A stability check: the 90 % is ours, not measured.)
use fv_wildlife::{body::Intent, brain::MindBrain, sim::Sim, species::*, units::*};

#[test]
fn a_deer_leaves_thin_browse_for_good() {
    let mut s = Sim::new(5, 48, 48);
    let c = s.valley.width_cm() / 2;
    // Full bushes everywhere, and nothing else to eat.
    let w = s.valley.w;
    for t in &mut s.valley.tiles { t.veg = [0; fv_wildlife::world::NT]; t.veg[1] = 768_000; }
    s.place(ROE_I, true, 700, c, c);
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    // (Three days on full bushes; then what is within 80 m of it is browsed down.)
    for _ in 0..3 * DAY { s.step(&mut b); }
    let (cx, cy) = (s.animals[0].x, s.animals[0].y);
    for (i, t) in s.valley.tiles.iter_mut().enumerate() {
        let (x, y) = ((i as i32 % w) * TILE_CM + TILE_CM / 2 - cx, (i as i32 / w) * TILE_CM + TILE_CM / 2 - cy);
        if x.abs().max(y.abs()) < 8_000 { t.veg[1] = t.veg[1].min(120_000); }
    }
    s.close_books();
    let (mut good, mut thin) = (0u32, 0u32);
    for _ in 0..2 * DAY {
        s.step(&mut b);
        let a = &s.animals[0];
        if !matches!(a.intent, Intent::Forage { .. }) { continue; }
        if (a.x - cx).abs().max((a.y - cy).abs()) >= 7_500 { good += 1 } else { thin += 1 }
    }
    println!("fed {good} ticks on the good browse, {thin} on the thin; fat {}", s.animals[0].condition());
    assert!(good > 9 * thin && good > DAY / 8, "good {good}, thin {thin}");
    assert_eq!((s.mass_gap(), s.energy_gap()), (0, 0));
}
