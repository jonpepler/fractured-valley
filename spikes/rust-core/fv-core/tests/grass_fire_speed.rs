//! How fast a line of fire runs through dry grass in a wind, against fires
//! measured in the field. Run it at any wind, width and load with the example
//! `grass_fire_wind`, which holds the sources and their limits.
use fv_core::{cell::Cell, rad::Sky, sim::{Command, Scheduled, Sim}, substance::*, units::*, world::World};

/// Cells along the lawn.
pub const LONG: usize = 128;

/// A lawn 12.8 m long and `ny` cells across, `fill` ‰ of 500 g/m² at 8 %
/// moisture, lit along its windward end in a wind of `wind` mm/s: the world
/// after it, and the tick the front reached each cell of three rows (at a
/// quarter, a half and three quarters across). It has reached a cell once a
/// tenth of its grass has burnt.
pub fn fronts(wind: i64, ny: usize, fill: i64) -> (Sim, [usize; 3], Vec<Vec<u64>>) {
    let (nx, nz) = (LONG, 32);
    let t = celsius(20);
    let mut w = World::new(nx, ny, nz, 11, t);
    let subs = w.subs.clone();
    for y in 0..ny { for x in 0..nx {
        for z in 0..2 { w.set(x, y, z, Cell::solid_of(SOIL, 1_000, 100, t, &subs)) }
        w.set(x, y, 2, Cell::solid_of(GRASS, fill, 80, t, &subs));
    }}
    fv_core::scene::bond_all(&mut w, fv_core::scene::natural_bonds);
    let mut s = Sim::new(w, Sky::afternoon());
    s.flow.wind_mean = [wind, 0];
    for _ in 0..200 { s.step() }
    let start = s.world.tick;
    let mut seq = 0;
    for t in 0..60 { for y in 0..ny { for x in 6..8 {
        seq += 1;
        s.schedule(Scheduled { tick: start + t, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: 2, energy: joules(400) } })
    }}}
    let rows = [ny / 4, ny / 2, ny * 3 / 4];
    let full: Vec<Vec<i64>> = rows.iter().map(|&y| (0..nx).map(|x| s.world.get(x, y, 2).solid_mass().0).collect()).collect();
    let mut at = vec![vec![0u64; nx]; rows.len()];
    for t in 1..=6_000u64 {
        s.step();
        for (r, &y) in rows.iter().enumerate() { for x in 0..nx {
            if at[r][x] == 0 && s.world.get(x, y, 2).solid_mass().0 < full[r][x] * 9 / 10 { at[r][x] = t }
        }}
        if at.iter().all(|r| r[115] > 0) { break }
    }
    (s, rows, at)
}

/// How fast the front ran along a row from cell `p` to `q`, m/min (0: it never got there).
pub fn speed(v: &[u64], p: usize, q: usize) -> f64 { if v[p] > 0 && v[q] > v[p] { (q - p) as f64 * 0.1 / ((v[q] - v[p]) as f64 * 0.05) * 60.0 } else { 0.0 } }

/// Known gap (bug 132, filed 31 Dec 2026, due 9 Jan 2027): fire runs too
/// slowly through dry grass in a wind. Down the middle of a line of fire
/// 4.8 m wide, m/min:
///
/// | Wind | Before 6ec5de4a | Now | Measured |
/// |---|---|---|---|
/// | 1 m/s | 22.5 | 15.2 | 14 to 20 |
/// | 2 m/s | 41.5 | 22.8 | 28 to 40 |
/// | 4 m/s | 69.5 | 38.0 | 56 to 78 |
///
/// 6ec5de4a turned it: grass burns away at the rate of what it held when it
/// caught, and a tuft only partly lit burns only its lit share. Before it,
/// fire ran too fast (filed 27 Dec 2026, the second column).
///
/// (28.5, 48.7 and 87.0 until flames gave off a fixed share of their heat as
/// light, 30 %, instead of far less: the 4 m/s row is inside now, the 2 m/s
/// row just over.)
///
/// Measured: Cheney, Gould & Catchpole 1993, Int. J. Wildland Fire 3:31-44,
/// figure 8, cut grass, one treatment nearly this bed (11 cm, 225 g/m²,
/// 7.6 % moisture). Two things keep it from being an even match. Their lightest
/// wind was 1.9 m/s, so the first row is drawn on past their data. And their
/// wind is measured at 2 m. Ours at 2 m (flat above the grass, 40 cm up) is
/// 1.21, 2.42 and 4.83 m/s for the rows' 1, 2 and 4, so like for like the
/// bars are those at 1.2, 2.4 and 4.8 m/s. Cheney's wide-fire rule as Mell et
/// al. 2007 give it (eqn 3) is for natural grass, and gives 20.5, 36.9 and
/// 69.4 m/min there. Our bed (10 cm, 200 g/m²) is cut grass, which Cheney,
/// Gould & Catchpole 1998 (Int. J. Wildland Fire 8:1-13) give its own rule,
/// with wind at 10 m: about 84 % of natural. Taking 10 m wind as 1.26 to 1.38
/// times 2 m (a 1/7 power law to a log law with roughness 3 cm; neither
/// measured), the cut-grass bars at 8 % moisture are 10.5 to 12.8, 30.4 to 33.8
/// and 62.4 to 68.0 m/min. Ours is fast at 1 m/s (119 to 145 %), 67 to 75 % at
/// 2 and 56 to 61 % at 4: the front answers wind too weakly (bug 132), and is
/// not too slow throughout. (The 1998 rule read from public code of the CSIRO
/// model; the paper itself unread.)
/// The rows stay as they are until bug 132's cure, when the wind is to be set
/// so that 2 m reads 1, 2 and 4. Fires were too fast before blades had their real
/// surface as well (25.1, 44.5 and 71.2 in the same runs).
///
/// The likely next cause, not tested: finer blades take up heat faster, so
/// something else about the bed is too easy on the fire: how densely it
/// is packed, its moisture, or the heat lost upward. Don't tune the spread
/// to fit. (`#[ignore]`d for its length; run every night, slow-tests.yml.)
#[test]
#[ignore]
#[should_panic(expected = "slower than fires measured in grass")]
fn fire_runs_through_grass_as_fast_as_measured() {
    let runs: Vec<(i64, f64, [f64; 2])> = std::thread::scope(|t| {
        let h: Vec<_> = [(1_000, [14.0, 20.0]), (2_000, [28.0, 40.0]), (4_000, [56.0, 78.0])].map(|(wind, range)| t.spawn(move || {
            let (s, _, at) = fronts(wind, 48, 400);
            assert_eq!((s.energy_gap(), s.mass_gap()), (0, 0), "books at {wind} mm/s");
            (wind, speed(&at[1], 20, 115), range)
        })).into_iter().collect();
        h.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for (wind, v, [lo, hi]) in &runs { eprintln!("fire in grass at {} m/s of wind: {v:.1} m/min, measured {lo} to {hi}", wind / 1_000) }
    assert!(runs.iter().all(|(_, v, [lo, _])| v >= lo), "slower than fires measured in grass: {runs:.1?}");
    assert!(runs.iter().all(|(_, v, [_, hi])| v <= hi), "faster than fires measured in grass: {runs:.1?}");
}
