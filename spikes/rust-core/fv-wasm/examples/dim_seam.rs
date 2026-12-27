//! The seam between refined land's light (the simulation's) and the far
//! land's (the view's quiet light) by sky: a patch of the generated valley
//! 7 bricks (5.6 m) across refined, and held so by air put just above each
//! brick's grass and a touch of heat just under it, the sky held, and over
//! its refined tops the two lights for the same cells, W/m² summed over
//! red, green and blue, kind by kind and by how far each is from its light
//! window's side (the simulation lights only its windows, each a box of
//! its own, and leaves the rest in the quiet light: those are left out),
//! at 8 to 300 ticks.
//!
//!   cargo run --release -p fv-wasm --example dim_seam -- [pile|fire] 3 1 0 -1 s150c s3 s1 u500000 u50000
//!
//! A number is the sun's height (the clip's sky); `sN` the sky's light
//! alone, N W/m² (`c`: overcast); `uN` the twilight alone, N µW/m² from
//! straight overhead through the moon's channel, as the game sends it
//! below 1 W/m². `pile` adds the dusk clip's campfire pile in stone on its
//! cleared patch, heated as the clip lights it; `fire`, the clip's fire.
use fv_core::rad::Sky;
use fv_core::view::{AIR, POROUS};
use fv_wasm::sandbox::Sandbox;

fn sky_at(elev: f64) -> Sky {
    let up = elev.to_radians().sin();
    if up <= 0.02 {
        let tw = 3.0 * 10f64.powf(-(-up.asin().to_degrees()) / 3.0);
        let mut s = Sky::NIGHT;
        if tw >= 1.0 { s.sky_w_m2 = tw.round() as i64 } else if tw * 1e6 >= 1.0 { s.moon_uw_m2 = (tw * 1e6) as i64 }
        return s;
    }
    let h = elev.to_radians().cos();
    let az = (250.0 - 1.3 * (8.0 - elev)).to_radians();
    Sky { sun_w_m2: (1000.0 * up.powf(0.6)) as i64, sun_dir: [az.sin() * h, az.cos() * h, -up].map(|v| (v * 65_536.0) as i64), sky_w_m2: (60.0 * up.sqrt()) as i64, ..Sky::NIGHT }
}

fn sky_of(spec: &str) -> Sky {
    if let Some(n) = spec.strip_prefix('s') {
        let (n, cloud) = n.strip_suffix('c').map_or((n, false), |n| (n, true));
        Sky { sky_w_m2: n.parse().unwrap(), clear: !cloud, ..Sky::NIGHT }
    } else if let Some(n) = spec.strip_prefix('u') {
        Sky { moon_uw_m2: n.parse().unwrap(), ..Sky::NIGHT }
    } else { sky_at(spec.parse().unwrap()) }
}

/// (sim, quiet, n) for grass tops and bare tops lit by the simulation (a
/// refined cell outside its light windows is drawn in the quiet light, so
/// is left out), by how far they are from their light window's nearest
/// side: under 4 cells, 4–8, 8–16, 16 or more. Also how many were left out.
fn measure(s: &mut Sandbox) -> ([[[f64; 3]; 2]; 4], usize, Vec<[[i32; 3]; 2]>) {
    let view = s.valley_view().unwrap();
    let sim = s.sim();
    let v = s.valley_state().unwrap();
    let windows = sim.levels.as_ref().map_or(Vec::new(), |l| l.windows.clone());
    let b = fv_core::world::B as i64;
    let mut out = [[[0.0f64; 3]; 2]; 4];
    let mut unlit = 0;
    for z in 0..view.nz - 1 { for y in 0..view.ny { for x in 0..view.nx {
        let c = &view.cells[(z * view.ny + y) * view.nx + x];
        if c.kind == AIR || view.cells[((z + 1) * view.ny + y) * view.nx + x].kind != AIR { continue }
        let (gx, gy, gz) = (view.at[0] as i64 + x as i64, view.at[1] as i64 + y as i64, view.at[2] as i64 + z as i64);
        let k = fv_wasm::valley::key_of(gx as u16, gy as u16, gz as u16);
        if !fv_wasm::valley::fine(sim, k) { continue }
        let Some(q) = v.quiet_light(sim, gx, gy, gz) else { continue };
        if c.light == q { unlit += 1; continue }
        // Its window (bricks, inclusive): the cells from its nearest side.
        let Some(w) = windows.iter().find(|w| (0..3).all(|a| (k[a] >= w[0][a]) && (k[a] <= w[1][a]))) else { unlit += 1; continue };
        let side = [(gx - w[0][0] as i64 * b), ((w[1][0] as i64 + 1) * b - 1 - gx), (gy - w[0][1] as i64 * b), ((w[1][1] as i64 + 1) * b - 1 - gy)].into_iter().min().unwrap();
        let ring = if side < 4 { 0 } else if side < 8 { 1 } else if side < 16 { 2 } else { 3 };
        let r = &mut out[ring][(c.kind != POROUS) as usize];
        r[0] += c.light.iter().sum::<f32>() as f64; r[1] += q.iter().sum::<f32>() as f64; r[2] += 1.0;
    }}}
    (out, unlit, windows)
}

/// The refined bare tops lit by the simulation, taken apart: what the far
/// drawing reads there (its code, open faces, sun, sky and moon shares)
/// against the simulation's own cell (substance) and light, by band.
fn bare_parts(s: &mut Sandbox) {
    let view = s.valley_view().unwrap();
    let sim = s.sim();
    let v = s.valley_state().unwrap();
    let mut codes = std::collections::BTreeMap::new();
    let (mut n, mut top_open, mut shares, mut lsim, mut lq) = (0.0, 0.0, [0.0f64; 3], [0.0f64; 3], [0.0f64; 3]);
    for z in 0..view.nz - 1 { for y in 0..view.ny { for x in 0..view.nx {
        let c = &view.cells[(z * view.ny + y) * view.nx + x];
        if c.kind == AIR || c.kind == POROUS || view.cells[((z + 1) * view.ny + y) * view.nx + x].kind != AIR { continue }
        let (gx, gy, gz) = (view.at[0] as i64 + x as i64, view.at[1] as i64 + y as i64, view.at[2] as i64 + z as i64);
        if !fv_wasm::valley::fine(sim, fv_wasm::valley::key_of(gx as u16, gy as u16, gz as u16)) { continue }
        let Some(q) = v.quiet_light(sim, gx, gy, gz) else { continue };
        if c.light == q { continue }
        let (code, faces, sh) = v.quiet_parts(sim, gx, gy, gz).unwrap();
        *codes.entry((c.substance, code)).or_insert(0) += 1;
        n += 1.0;
        if faces & fv_wasm::valley::OPEN_PZ != 0 { top_open += 1.0 }
        for k in 0..3 { shares[k] += sh[k] as f64; lsim[k] += c.light[k] as f64; lq[k] += q[k] as f64 }
    }}}
    println!("    bare tops {n}: (sim substance, far code) {codes:?}; far top open {:.2}; far shares sun {:.3} sky {:.3} moon {:.3}", top_open / n, shares[0] / n, shares[1] / n, shares[2] / n);
    println!("    light by band: simulation {:?}, quiet {:?}", lsim.map(|v| (v / n * 1000.0).round() / 1000.0), lq.map(|v| (v / n * 1000.0).round() / 1000.0));
}

/// Bricks each side of the centre refined and held so (a patch 2N + 1
/// bricks across).
const N: i32 = 3;

fn main() {
    // `pile`: also the clip's campfire pile, in stone, on its cleared
    // patch south-east of the centre, heated as the clip lights its fire.
    // `fire`: the clip's own fire there instead, kindling and wood, lit.
    let fire = std::env::args().any(|a| a == "fire");
    let pile = fire || std::env::args().any(|a| a == "pile");
    for spec in std::env::args().skip(1).filter(|a| a != "pile" && a != "fire") {
        let sky = sky_of(&spec);
        println!("{spec}: sun {} W/m², sky {} W/m², twilight/moon {} µW/m²", sky.sun_w_m2, sky.sky_w_m2, sky.moon_uw_m2);
        let mut s = Sandbox::generated(40, 7).unwrap();
        let size = s.size();
        let (cx, cy) = (size[0] as i32 / 2, size[1] as i32 / 2);
        let gz = s.ground(cx, cy);
        s.set_focus(cx, cy);
        s.set_screen(cx, cy, gz, 0, 480, 300);
        // Refine each brick column (an edit of the air just above the
        // ground), then hold it refined with a touch of heat in its ground.
        let mut warm = Vec::new();
        for j in -N..=N { for i in -N..=N {
            let (x, y) = ((cx / 8 + i) * 8 + 4, (cy / 8 + j) * 8 + 4);
            let z = s.ground(x, y);
            s.put_box(x, y, z + 3, x, y, z + 3, "air", 0, false, 0, 10.0).unwrap();
            warm.push((x, y, z));
        }}
        let mut torch = Vec::new();
        if pile {
            let (fx, fy) = (cx + 3, cy + 3);
            for y in fy - 4..fy + 8 { for x in fx - 4..fx + 8 {
                let z = s.ground(x, y);
                s.put_box(x, y, z, x, y, z, "solid", fv_core::substance::SOIL, false, 0, 10.0).unwrap();
                s.put_box(x, y, z + 1, x, y, z + 4, "air", 0, false, 0, 10.0).unwrap();
                let (i, j) = (x - fx, y - fy);
                if (0..4).contains(&i) && (0..4).contains(&j) {
                    use fv_core::substance::{KINDLING, STONE, WOOD};
                    s.put_box(x, y, z + 1, x, y, z + 1, "solid", if fire { KINDLING } else { STONE }, false, 0, 15.0).unwrap();
                    s.put_box(x, y, z + 2, x, y, z + 2, "solid", if !fire { STONE } else if (x + y) % 2 == 0 { KINDLING } else { WOOD }, false, 0, 15.0).unwrap();
                    if fire && (j == 0 || j == 3) { s.put_box(x, y, z + 3, x, y, z + 3, "solid", WOOD, false, 0, 15.0).unwrap(); }
                    if [(0, 0), (2, 1), (1, 3), (3, 2)].contains(&(i, j)) { torch.push((x, y, z + 1)) }
                }
            }}
        }
        s.sim_mut().sky = sky;
        let mut t = 0;
        for at in [8, 40, 100, 200, 300] {
            while t < at {
                // (A command keeps its brick refined: air put on the air
                // just above the grass, and a touch of heat just below it.)
                if t % 10 == 0 { for p in &warm { s.put_box(p.0, p.1, p.2 + 1, p.0, p.1, p.2 + 1, "air", 0, false, 0, 10.0).unwrap(); s.heat(p.0, p.1, p.2 - 1, 5); } }
                if t < 200 { for p in &torch { s.heat(p.0, p.1, p.2, 250); } }
                s.step(1); t += 1
            }
            let (m, unlit, windows) = measure(&mut s);
            println!("  tick {at:3}: {unlit} refined tops in the quiet light (not lit by the simulation); windows (bricks) {windows:?}");
            for (d, row) in m.iter().enumerate() { for (name, r) in ["grass", "bare"].iter().zip(row) {
                if r[2] == 0.0 { continue }
                println!("  tick {at:3} {:>12} {name:5}: {:5} tops, simulation {:.4}, quiet {:.4}, far/sim ×{:.2}", ["side 0–3", "side 4–7", "side 8–15", "side 16+"][d], r[2], r[0] / r[2], r[1] / r[2], r[1] / r[0].max(1e-12));
            }}
            if pile && at >= 100 { bare_parts(&mut s) }
        }
    }
}
