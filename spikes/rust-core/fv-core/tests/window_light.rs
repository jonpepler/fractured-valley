//! Bug 95: a detailed window's own light leaving its box by a side or the
//! floor goes on to the valley's ground (`rad::walk_outside`), instead of
//! being booked as gone to the sky.

use fv_core::checkpoint;
use fv_core::gen::{Edits, Generator, Params as GenParams};
use fv_core::levels::Params;
use fv_core::rad::Sky;
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::GRASS;
use fv_core::units::*;
use fv_core::world::B;

/// The valley fire (as `across_machines`), at night with no moon: the first
/// grass east of the valley floor, 4 × 4 cells heated for 60 ticks, in a box
/// of 16 × 16 bricks. Also the fire's middle (cells).
fn valley_fire_at_night() -> (Sim, [f64; 2]) { valley_fires_at_night(&[0]) }

/// [`valley_fire_at_night`] with a fire at each of `ys` cells along y from
/// the first (each its own 4 × 4 cells, on the ground there).
fn valley_fires_at_night(ys: &[i64]) -> (Sim, [f64; 2]) {
    let g = Generator::new(7, GenParams::default());
    let f = (0..400i64).map(|d| { let (x, y) = (g.params().valley_x + 30 + d, 160); [x, y, g.height(x, y) + 1] })
        .find(|p| { let key = [p[0].div_euclid(8) as i32, p[1].div_euclid(8) as i32, p[2].div_euclid(8) as i32]; let l = ((p[2].rem_euclid(8) * 8 + p[1].rem_euclid(8)) * 8 + p[0].rem_euclid(8)) as usize; g.brick(key).cell(l).substance == GRASS }).expect("grass");
    let n = 16;
    let (x0, y0) = ((f[0] / 8) as i32 - n / 2, (f[1] / 8) as i32 - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let corner = [x0, y0, lo];
    let w = g.pool(Edits::new(), corner, [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::NIGHT);
    let p = [f[0] - corner[0] as i64 * 8, f[1] - corner[1] as i64 * 8, f[2] - corner[2] as i64 * 8].map(|v| v as usize);
    let (mut seq, mut fine) = (0, Vec::new());
    for &dy0 in ys {
        let (x, y) = (f[0], f[1] + dy0);
        let q = [p[0], (p[1] as i64 + dy0) as usize, (g.height(x, y) + 1 - corner[2] as i64 * 8) as usize];
        for t in 0..60 { for dy in 0..4 { for dx in 0..4 {
            seq += 1;
            sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: (q[0] + dx) as u16, y: (q[1] + dy) as u16, z: q[2] as u16, energy: joules(400) } });
        }}}
        for dy in 0..4 { for dx in 0..4 { let k = [((q[0] + dx) / B) as i32, ((q[1] + dy) / B) as i32, (q[2] / B) as i32]; if !fine.contains(&k) { fine.push(k) } } }
    }
    sim.enable_levels_gen(Params { split: 99, ..Params::default() }, &fine);
    (sim, [p[0] as f64 + 2.0, p[1] as f64 + 2.0])
}

/// Visible light that reached each 10 cm ring round `c` this tick, per
/// column: inside the windows (their `Light::incident`) and outside them
/// (`Sim::outside_light`), every cell of each column.
fn rings(sim: &Sim, c: [f64; 2], sum: &mut [f64], cols: &mut [f64]) {
    let w = &sim.world;
    let lv = sim.levels.as_ref().unwrap();
    let ring = |x: f64, y: f64| (((x + 0.5 - c[0]).powi(2) + (y + 0.5 - c[1]).powi(2)).sqrt()) as usize;
    for y in 0..w.ny { for x in 0..w.nx {
        let k = ring(x as f64, y as f64);
        if k >= sum.len() { continue }
        cols[k] += 1.0;
        for (i, [lo, hi]) in lv.windows.iter().enumerate() {
            let (bx, by) = ((x / B) as i32, (y / B) as i32);
            if bx < lo[0] || bx > hi[0] || by < lo[1] || by > hi[1] { continue }
            let ww = &sim.window_boxes[i].as_ref().unwrap().world;
            let light = if i == 0 { &sim.light } else { &sim.lights[i - 1] };
            for lz in 0..ww.nz {
                if let Some(j) = ww.try_idx(x - lo[0] as usize * B, y - lo[1] as usize * B, lz) { let l = light.incident[j]; sum[k] += (l[0] + l[1] + l[2]) as f64 }
            }
        }
    }}
    for (q, l) in &sim.outside_light {
        let k = ring(q[0] as f64, q[1] as f64);
        if k < sum.len() { sum[k] += (l[0] + l[1] + l[2]) as f64 }
    }
}

/// The firelight on the ground falls off smoothly from 0.6 m to 4 m round
/// the valley fire at night, across its window's edge (about 2.2 m out):
/// each 10 cm ring gets at least half what the ring inside it does, and the
/// ground 3-4 m out, beyond the window, gets some. Before bug 95 the light
/// stopped at the window's edge (a ring of none), as a hard square in the
/// picture. The books are exact every tick.
#[test]
fn firelight_crosses_a_windows_edge_without_a_step() {
    let (mut sim, c) = valley_fire_at_night();
    let (mut sum, mut cols) = (vec![0f64; 45], vec![0f64; 45]);
    for t in 0..120 {
        sim.step();
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {t}");
        if t >= 40 && t % 10 == 0 { rings(&sim, c, &mut sum, &mut cols) }
    }
    let per: Vec<f64> = sum.iter().zip(&cols).map(|(s, n)| s / n.max(1.0)).collect();
    for k in 7..40 { assert!(per[k] >= 0.5 * per[k - 1], "ring {:.1} m gets {:.1} against {:.1} inside it: {per:.1?}", k as f64 / 10.0, per[k], per[k - 1]) }
    assert!(per[30..40].iter().all(|&v| v > 0.0), "beyond the window, 3 to 4 m out: {:.1?}", &per[30..40]);
}

/// The light handed on is worked out and used within the tick, so a run
/// saved mid-burn goes on exactly, the light outside the windows too.
#[test]
fn a_fire_s_light_beyond_its_window_resumes_exactly_from_a_save() {
    let (mut a, _) = valley_fire_at_night();
    for _ in 0..50 { a.step() }
    let mut b = checkpoint::import(&checkpoint::export(&a));
    for t in 0..10 {
        a.step();
        b.step();
        assert_eq!(a.hash(), b.hash(), "tick {t}");
        assert_eq!(a.outside_light, b.outside_light, "tick {t}: the light outside the windows");
        assert_eq!(a.outside_walked, b.outside_walked, "tick {t}: how the rest ended");
    }
    assert!(!a.outside_light.is_empty(), "the fire lights nothing outside its window: the test no longer tests this");
}

/// Visible light that reached valley column (x, y) this tick, every cell
/// of it, inside a window (its `Light::incident`) or outside (`Sim::outside_light`).
fn column_light(sim: &Sim, cols: &dyn Fn(usize, usize) -> bool) -> f64 {
    let w = &sim.world;
    let lv = sim.levels.as_ref().unwrap();
    let mut sum = 0.0;
    for (i, [lo, hi]) in lv.windows.iter().enumerate() {
        let ww = &sim.window_boxes[i].as_ref().unwrap().world;
        let light = if i == 0 { &sim.light } else { &sim.lights[i - 1] };
        for y in lo[1] as usize * B..(hi[1] as usize + 1) * B { for x in lo[0] as usize * B..(hi[0] as usize + 1) * B {
            if x >= w.nx || y >= w.ny || !cols(x, y) { continue }
            for lz in 0..ww.nz { if let Some(j) = ww.try_idx(x - lo[0] as usize * B, y - lo[1] as usize * B, lz) { let l = light.incident[j]; sum += (l[0] + l[1] + l[2]) as f64 } }
        }}
    }
    for (q, l) in &sim.outside_light { if cols(q[0] as usize, q[1] as usize) { sum += (l[0] + l[1] + l[2]) as f64 } }
    sum
}

/// Two fires 4 m apart along y, each in its own window: the ground between
/// them gets the light of both. What it gets with both alight is within
/// 10 % of what it gets from each alone, added (light adds; the fires
/// barely change each other in their first seconds).
#[test]
fn two_fires_light_the_ground_between_them() {
    // Visible light on the strip between them, 1.6 to 2.4 m from each,
    // 40 cm wide, over ticks 40..100.
    let strip = |ys: &[i64]| -> f64 {
        let (mut sim, c) = valley_fires_at_night(ys);
        let mut sum = 0.0;
        for t in 0..100 {
            sim.step();
            assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {t}");
            if t < 40 { continue }
            sum += column_light(&sim, &|x, y| { let (dx, dy) = (x as f64 + 0.5 - c[0], y as f64 + 0.5 - c[1]); dx.abs() < 2.0 && (-24.0..-16.0).contains(&dy) });
        }
        sum
    };
    let (a, b, both) = (strip(&[0]), strip(&[-40]), strip(&[0, -40]));
    eprintln!("the strip between: {a:.0} µJ from the first alone, {b:.0} from the second, {both:.0} from both");
    assert!(a > 0.0 && b > 0.0, "each fire alone lights the strip: {a} and {b} µJ");
    assert!((both / (a + b) - 1.0).abs() < 0.1, "both alight: {both} µJ, each alone {a} and {b} µJ");
}

/// The fire's fine ground is more than one window: strips along its main one
/// (at 120 ticks, 14 of them). Light walked out of the fire's window into a
/// strip beside it is the strip's ground's light too: no window's own light
/// holds it, so before `outside_light` listed cells inside windows the
/// strips' ground read dark 2.2 to 3.7 m out (a third of a plain box's
/// light there, against two thirds nearer the fire). Here the ground of the
/// other windows 2.2 to 3.7 m from the fire gets at least 0.9 of the light a
/// column in no window does at the same distances (1.41 of it, 28 Dec 2026;
/// 0.63 while their cells were left out), and the books are exact.
#[test]
fn the_ground_of_the_windows_beside_a_fire_shows_its_light() {
    let (mut sim, c) = valley_fire_at_night();
    let (mut side, mut side_cols, mut open, mut open_cols) = (0f64, 0f64, 0f64, 0f64);
    for t in 0..120 {
        sim.step();
        assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {t}");
        if t < 40 || t % 10 != 0 { continue }
        let w = &sim.world;
        let lv = sim.levels.as_ref().unwrap();
        let in_window = |x: usize, y: usize| lv.windows.iter().position(|[lo, hi]| { let (bx, by) = ((x / B) as i32, (y / B) as i32); bx >= lo[0] && bx <= hi[0] && by >= lo[1] && by <= hi[1] });
        let fire = in_window(c[0] as usize, c[1] as usize).expect("the fire is in a window");
        let mut light = vec![0f64; w.nx * w.ny];
        for (i, [lo, _]) in lv.windows.iter().enumerate() {
            let ww = &sim.window_boxes[i].as_ref().unwrap().world;
            let l = if i == 0 { &sim.light } else { &sim.lights[i - 1] };
            for lz in 0..ww.nz { for ly in 0..ww.ny { for lx in 0..ww.nx {
                if let Some(j) = ww.try_idx(lx, ly, lz) { let v = l.incident[j]; light[(ly + lo[1] as usize * B) * w.nx + lx + lo[0] as usize * B] += (v[0] + v[1] + v[2]) as f64 }
            }}}
        }
        for (q, l) in &sim.outside_light { light[q[1] as usize * w.nx + q[0] as usize] += (l[0] + l[1] + l[2]) as f64 }
        for y in 0..w.ny { for x in 0..w.nx {
            let r = ((x as f64 + 0.5 - c[0]).powi(2) + (y as f64 + 0.5 - c[1]).powi(2)).sqrt() / 10.0;
            if !(2.2..3.7).contains(&r) { continue }
            match in_window(x, y) {
                Some(i) if i != fire => { side += light[y * w.nx + x]; side_cols += 1.0 }
                None => { open += light[y * w.nx + x]; open_cols += 1.0 }
                _ => {}
            }
        }}
    }
    let (side, open) = (side / side_cols.max(1.0), open / open_cols.max(1.0));
    eprintln!("2.2 to 3.7 m out: {side:.1} µJ a column in the other windows ({side_cols} column readings), {open:.1} in none ({open_cols})");
    assert!(side_cols > 0.0 && open_cols > 0.0, "both kinds of ground are there");
    assert!(side >= 0.9 * open, "the other windows' ground: {side:.1} µJ a column against {open:.1} in no window");
}
