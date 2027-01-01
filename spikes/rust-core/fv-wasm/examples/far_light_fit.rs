//! Fits the far land's light on plants to the simulation's again. Run it when
//! a plant's surface or colour changes, or how the simulation lets the sky's
//! light in; put what it prints into the constants, and run it once more (each
//! part is fitted with the others as they are compiled).
//!
//!   cargo run --release -p fv-wasm --example far_light_fit
//!
//! 1. `valley::PASS`, what plants let through, on a 10 cm box of the valley
//!    round a tree (`light_check`'s rows). Of the sky's light: open soil tops
//!    under cloud and at twilight get what the simulation gives them (test
//!    `bare_tops_take_the_skys_light_alone_as_the_simulation_does`). Of the
//!    skies that do, and the sun's: the worst
//!    well-lit row in the afternoon is as near as may be (test
//!    `quiet_light_matches_the_simulation`), with the flat valley's soil and
//!    grass (test `refined_ground_is_lit_like_the_quiet_land`). And `far_light::BOUNCE`, from the
//!    cells there that neither sun nor sky gets to.
//! 2. `far_light::SKY_OPEN_TUFT` and `TUFT_SUN_FIT`, what a tuft's top
//!    catches: refined grass under cloud, then under a clear sun every 2° from
//!    2° to 60° (test `far_grass_is_as_bright_as_refined_grass`).
use fv_core::{rad::Sky, sim::{Command, Fill, Scheduled, Sim}, units::celsius, view};
use fv_draw::far_light::*;
use fv_wasm::valley::{self, LightRow, Pass, PASS};

fn sum(a: &[f64; 3]) -> f64 { a.iter().sum() }
/// The view's light over the simulation's, over the rows `keep` keeps.
fn ratio(rows: &[LightRow], keep: impl Fn(&LightRow) -> bool) -> f64 {
    let (mut s, mut v) = (0.0, 0.0);
    for r in rows.iter().filter(|r| keep(r)) { s += sum(&r.sim) * r.n as f64; v += sum(&r.view) * r.n as f64 }
    v / s
}
fn top(r: &LightRow) -> bool { r.what.contains("top open") }

fn main() {
    let cloud = Sky { sky_w_m2: 150, clear: false, ..Sky::NIGHT };
    // (`tuft`: the second part alone.)
    if std::env::args().any(|a| a == "tuft") { return tuft(cloud) }
    let twilight = Sky { sky_w_m2: 2, ..Sky::NIGHT };
    let sims: Vec<Sim> = std::thread::scope(|t| {
        let h: Vec<_> = [cloud, twilight, Sky::afternoon()].map(|k| t.spawn(move || valley::light_check_under(10.0, 40, k).0)).into_iter().collect();
        h.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let soil = |sky: [f32; 2]| { let r = |k: usize| ratio(&valley::light_rows(&sims[k], Pass { sky, ..PASS }), |r| r.what.starts_with("soil") && top(r)); (r(0), r(1)) };
    let spread = |rows: &[LightRow]| { let (mut e, mut w) = (0.0, 0.0); for r in rows.iter().filter(|r| top(r)) { let s = sum(&r.sim); e += r.n as f64 * (sum(&r.view) - s).abs(); w += s * r.n as f64 } e / w };
    let mut skies = Vec::new();
    for l in 1..=16 {
        let l = l as f32 * 0.2;
        // The grass's, by halving, so that soil under cloud and at twilight comes out right between them.
        let (mut lo, mut hi) = (0.1f32, 7.0f32);
        for _ in 0..12 { let m = (lo + hi) / 2.0; let (a, b) = soil([m, l]); if a * b > 1.0 { lo = m } else { hi = m } }
        let sky = [(lo + hi) / 2.0, l];
        let ((a, b), e) = (soil(sky), spread(&valley::light_rows(&sims[0], Pass { sky, ..PASS })));
        println!("sky: grass {:.4}, leaves {l:.2}: soil ×{a:.3} under cloud, ×{b:.3} at twilight; all open tops off by {:.0} % on average", sky[0], 100.0 * e);
        if l <= 2.0 && (a - 1.0).abs() <= 0.02 && (b - 1.0).abs() <= 0.02 { skies.push(sky) }
    }
    // Bounced light: what is left where neither sun nor sky gets to.
    let sunny = sims[2].sky;
    let sun: f64 = valley::quiet_light(&sunny).sun.iter().sum::<f32>() as f64;
    let of = |r: &LightRow| if r.what.starts_with("grass") || r.what.starts_with("leaves") { TUFT as f64 * sun } else { sun };
    let bounce_of = |sky: [f32; 2]| {
    let dark = valley::light_rows(&sims[2], Pass { sky, ..PASS });
    let (mut s, mut k) = (0.0, 0.0);
    for r in dark.iter().filter(|r| r.what.contains("sun none") && r.what.contains("sky none")) { s += sum(&r.sim) * r.n as f64; k += of(r) * r.n as f64 }
    // (With a sky pass that lets some sky reach every cell, no row is left
    // that neither gets to: keep the bounce as it is.)
    if k > 0.0 { s / k } else { BOUNCE as f64 }
    };
    // The furthest toward a limit of either test: the worst row (3/4 to 4/3), all rows
    // together (within a tenth), and the flat valley's grass and soil (4/5 to 5/4).
    let (flat, drawn) = valley::seam_valley(24, 60, None);
    let drawn = std::cell::RefCell::new(drawn);
    // Each sky's best sun, and of those the sky that comes nearest: how the leaves
    // let the sky through is judged by the tests' rows too, not by the open tops'
    // average alone (which took leaves so clear that two rows of them were 2 times out).
    let mut all = Vec::new();
    for sky in skies {
    let bounce = bounce_of(sky);
    let view = |r: &LightRow| sum(&r.view) + (bounce - BOUNCE as f64) * of(r);
    let score = |(beam, build): ([f32; 2], f32)| {
        let rows = valley::light_rows(&sims[2], Pass { sky, beam, build });
        let bad = |r: &LightRow| (view(r) / sum(&r.sim)).ln().abs();
        let worst = rows.iter().filter(|r| r.n >= 300 && sum(&r.sim) >= 20.0).max_by(|a, b| bad(a).total_cmp(&bad(b))).unwrap();
        let (s, v) = rows.iter().fold((0.0, 0.0), |(s, v), r| (s + sum(&r.sim) * r.n as f64, v + view(r) * r.n as f64));
        let mut d = drawn.borrow_mut();
        d.pass = Pass { sky, beam, build };
        let lit = |kind: &str, q: f64| if kind == "soil" { bounce - BOUNCE as f64 } else { (bounce - BOUNCE as f64) * TUFT as f64 } * sun + q;
        let seam: Vec<(String, f64)> = valley::seam_rows(&flat, &mut d).into_iter().filter(|r| r.1 >= 300).map(|(k, _, s, q)| { let x = lit(&k, q) / s; (k, x) }).collect();
        let edge = seam.iter().map(|r| r.1.ln().abs() / 1.25f64.ln()).fold(0.0, f64::max);
        ((bad(worst) / 0.285).max((v / s - 1.0).abs() / 0.1).max(edge), (beam, build), format!("worst well-lit row ×{:.2} ({}), all ×{:.3}, flat valley {seam:.2?}", view(worst) / sum(&worst.sim), worst.what, v / s))
    };
    let mut tried: Vec<_> = (0..=4).flat_map(|c| (2..=6).flat_map(move |g| (1..=5).map(move |l| ([g as f32, 0.3 + l as f32 * 0.4], c as f32 * 0.5)))).map(&score).collect();
    for step in [0.5f32, 0.25] {
        tried.sort_by(|a, b| a.0.total_cmp(&b.0));
        let ([g, l], c) = tried[0].1;
        tried.extend((-1..=1).flat_map(|i| (-1..=1).flat_map(move |j| (-1..=1).map(move |k| ([g + i as f32 * step, l + j as f32 * step * 0.4], (c + k as f32 * step * 0.5).max(0.0))))).map(&score));
    }
    tried.sort_by(|a, b| a.0.total_cmp(&b.0));
    println!("sky: {sky:.4?}, bounce {bounce:.5}");
    for (e, b, what) in tried.iter().take(3) { println!("sun: grass {:.2}, leaves {:.2}, build {:.2}: {:.0} % of the limits: {what}", b.0[0], b.0[1], b.1, e * 100.0) }
    all.push((tried[0].0, sky, tried[0].1, bounce));
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (e, sky, (beam, build), bounce) = all[0];
    println!("PASS.sky: {sky:.4?}\nBOUNCE: {bounce:.5} (now {BOUNCE})\nPASS.beam: {beam:.3?}, build {build:.3} ({:.0} % of the limits)", e * 100.0);
    let view = |r: &LightRow| sum(&r.view) + (bounce - BOUNCE as f64) * of(r);
    // (`rows`: the afternoon's rows with these.)
    if std::env::args().any(|a| a == "rows") { for r in valley::light_rows(&sims[2], Pass { sky, beam, build }) { println!("  {:44} n {:5} simulation {:6.1} view {:6.1} ×{:.2}", r.what, r.n, sum(&r.sim), view(&r), view(&r) / sum(&r.sim).max(1e-9)) } }
    tuft(cloud);
}

/// Refined grass in the valley under `sky`: the simulation's light on its
/// open tops, and what the sun and the sky would give them for a catch of 1,
/// and the bounced light (W/m², summed over the bands).
fn grass(sky: Sky) -> [f64; 4] {
    let (mut sim, mut v) = valley::build(40, 7);
    let (cx, cy) = (sim.world.nx / 2, sim.world.ny / 2);
    for d in 0..25u32 {
        let (x, y) = (cx - 16 + d as usize % 5 * 8, cy - 16 + d as usize / 5 * 8);
        let z = (0..sim.world.nz).rev().find(|&z| v.quiet_light(&sim, x as i64, y as i64, z as i64).is_some()).unwrap() + 3;
        sim.schedule(Scheduled { tick: sim.world.tick, peer: 0, seq: d, command: Command::Put { x: x as u16, y: y as u16, z: z as u16, fill: Fill::Air, t: celsius(10) } });
    }
    sim.step();
    sim.sky = sky;
    for _ in 0..8 { sim.step() }
    let (w, _) = v.view(&sim);
    let l = valley::quiet_light(&sky);
    let (sun, sk) = (l.sun.iter().sum::<f32>() as f64, l.sky.iter().sum::<f32>() as f64);
    let (mut o, m) = ([0.0; 4], 12);
    for z in 0..w.nz - 1 { for y in m..w.ny - m { for x in m..w.nx - m {
        let c = &w.cells[(z * w.ny + y) * w.nx + x];
        if c.kind != view::POROUS || w.cells[((z + 1) * w.ny + y) * w.nx + x].kind != view::AIR { continue }
        let Some((a, b, true)) = v.quiet_shares(&sim, w.at[0] as i64 + x as i64, w.at[1] as i64 + y as i64, w.at[2] as i64 + z as i64) else { continue };
        o[0] += c.light.iter().sum::<f32>() as f64;
        o[1] += TUFT as f64 * sun * a as f64;
        o[2] += TUFT as f64 * sk * b as f64;
        o[3] += TUFT as f64 * sun * BOUNCE as f64;
    }}}
    o
}

fn tuft(cloud: Sky) {
    let c = grass(cloud);
    let open = c[0] / c[2];
    println!("SKY_OPEN_TUFT: {open:.4} (now {SKY_OPEN_TUFT})");
    let mut pts = Vec::new();
    for k in 1..=30 {
        let e = (2.0 * k as f64).to_radians();
        let (u, h) = (e.sin(), e.cos());
        let g = grass(Sky { sun_w_m2: (1000.0 * u.powf(0.6)) as i64, sun_dir: [0.6 * h, 0.8 * h, -u].map(|v| (v * 65_536.0) as i64), sky_w_m2: (60.0 * u.sqrt()) as i64, ..Sky::NIGHT });
        pts.push((u, g));
    }
    // A s^P (1 − B s): the least mean of how far off the light is, as the test counts it.
    let off = |a: f64, p: f64, b: f64| pts.iter().map(|(u, g)| ((g[1] * a * u.powf(p) * (1.0 - b * u) + g[2] * open + g[3]) / g[0] - 1.0).abs()).sum::<f64>() / pts.len() as f64;
    let mut best = (f64::MAX, [0.0; 3]);
    for a in 50..=150 { for p in 30..=120 { for b in -10..=60 { let v = [a, p, b].map(|v| v as f64 * 0.01); let e = off(v[0], v[1], v[2]); if e < best.0 { best = (e, v) } } } }
    println!("TUFT_SUN_FIT: {:.2?}: {:.2} % off on average (now {TUFT_SUN_FIT:?}: {:.2} %)", best.1, best.0 * 100.0, 100.0 * off(TUFT_SUN_FIT[0] as f64, TUFT_SUN_FIT[1] as f64, TUFT_SUN_FIT[2] as f64));
}
