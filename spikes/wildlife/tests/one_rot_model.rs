//! Whether the wildlife's carcasses rot by the game's own rot, `fv-rot`.

use fv_wildlife::world::larvae_ppm;

/// A known gap, 27 December 2026: two rot models. `world.rs` keeps a private copy of
/// `fv-rot`'s rates, and its maggots are the greenbottle's that `fv-rot` gave up that day
/// for a bluebottle's. A body dead on 1 May feeds them for weeks longer here: at May's
/// 12 °C the bluebottle's are done in 17 days (178 degree-days above 1 °C).
///
/// It passes once the wildlife is built on `fv-rot`, not when the copy is brought up to date.
#[test]
#[should_panic(expected = "two rot models")] // fv-soak/known-gaps/
fn carcasses_in_the_wildlife_game_rot_by_the_one_model() {
    const DIED: u32 = 120;
    let done = (DIED..DIED + 100).filter(|&d| larvae_ppm(DIED, d) > 0).last().unwrap() - DIED + 1;
    eprintln!("a body dead on 1 May feeds maggots until day {done}, 17 by fv-rot");
    let on_rot = include_str!("../Cargo.toml").split("[dev-dependencies]").next().unwrap().lines().any(|l| l.starts_with("fv-rot"));
    assert!(on_rot, "two rot models: the wildlife's carcasses don't rot by fv-rot");
}
