//! How often a tree lays new shoots in summer mustn't decide its size.
//!
//! A stability check, with no measurement behind its limit: six-year birches
//! built every 10, 15 and 30 days end with the same wood to within a third,
//! the scatter seen between intervals once the rule was right (25 December
//! 2026: 0.92, 1.06 and 1.13 kg; before, 0.48, 1.06 and 3.11). Alone in its
//! file, as it sets the interval for the whole process.

use fv_plants::{nursery, species::BIRCH, tree::{BUILD_EVERY, BUILD_EVERY_IN_TEST}};
use std::sync::atomic::Ordering::Relaxed;

#[test]
fn how_often_a_birch_builds_does_not_decide_its_size() {
    let wood = |every: u32| {
        BUILD_EVERY_IN_TEST.store(every, Relaxed);
        let s = std::thread::scope(|s| [1, 2, 3].map(|seed| s.spawn(move || nursery::grow(BIRCH, 6, seed).stats)).map(|t| t.join().unwrap()));
        BUILD_EVERY_IN_TEST.store(BUILD_EVERY, Relaxed);
        let mean = |f: fn(&nursery::GrownStats) -> i64| s.iter().map(f).sum::<i64>() / 3_000_000;
        eprintln!("built every {every} days, mean of three: wood {} g, leaves {} g, sugar held {} g, {} cm tall", mean(|g| g.wood), mean(|g| g.leaves), mean(|g| g.reserve), s.iter().map(|g| g.height_cells).sum::<u32>() * 10 / 3);
        mean(|g| g.wood)
    };
    let (ten, now, thirty) = (wood(10), wood(BUILD_EVERY), wood(30));
    for (what, g) in [("10", ten), ("30", thirty)] { assert!((g - now).abs() * 3 <= now, "built every {what} days: {g} g of wood, against {now} g") }
}
