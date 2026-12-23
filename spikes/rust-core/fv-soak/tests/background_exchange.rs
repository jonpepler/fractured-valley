//! WO31 bug 19 and its review (WO27): in a generated valley, the faces
//! between the fine level and the coarse cells beside it move only what's
//! beyond the background air's own exchange, scaled as a coarse face scales
//! it. Sun-made windows (no fire) under a 2.5 m/s wind: both the fine air
//! (the soak's `air_drift`) and the coarse cells beside the windows stay
//! near their background. (Within 30 %: the coarse level's own cells run
//! up to 22 % off it in this wind, anywhere, not only beside the windows,
//! the drained-cells item parked in decision 10.10; before the fix the
//! cells beside the windows ran 180 % over.)
#[test]
fn still_windows_under_a_strong_wind_keep_the_air_beside_them() {
    let sc = fv_soak::Scenario::parse("scene valley 8 47791\nput lo8 lo8 0 4x4x1 solid:1 15\nput lo20 lo12 0 4x4x1 solid:1 15\nput lo30 lo30 0 4x4x1 solid:1 15\nstep 60\nwind -375 -2512\nstep 120\n").unwrap();
    let mut worst = 0i128;
    fv_soak::watch(&sc, |s, tick| {
        let sim = s.sim();
        if let Some((c, air, bg)) = sim.levels.as_ref().and_then(|l| l.worst_beside_fine()) {
            let off = (air - bg) as i128 * 1_000 / bg as i128;
            if off.abs() > worst.abs() { worst = off }
            assert!(off.abs() <= 300, "tick {tick}: the coarse cell {c} beside the fine level holds {air} µg against its background's {bg}");
        }
    });
    eprintln!("the coarse cells beside the windows: at most {worst} ‰ off their background");
    if let Err(f) = fv_soak::run(&sc, &fv_soak::Opts::default()) { panic!("{f:#?}") }
}
