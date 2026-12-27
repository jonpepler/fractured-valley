//! The dark patch round a campfire on refined land (WO28 dusk clip): the
//! clip's fire laid on the generated valley, the sky held at `SUN`°, and
//! over the refined grass and soil tops round it (the cleared square and
//! 2 cells round it left out) the simulation's light against the far
//! land's (quiet) light the same cell would get, W/m² summed over the
//! bands; first with the fire laid but not lit, then lit and burning.
//! Rows by distance from the fire say whether it is a plume or the patch.
//!
//!   cargo run --release -p fv-wasm --example fire_seam -- 3 0 [stone]
//!   cargo run --release -p fv-wasm --example fire_seam -- soot
use fv_core::rad::Sky;
use fv_core::substance::{KINDLING, SOIL, WOOD};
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

fn measure(s: &mut Sandbox, f: (i32, i32), what: &str) {
    let view = s.valley_view().unwrap();
    let v = s.valley_state().unwrap();
    // [near ring 3–8 cells, 8–16, 16+] × (sim, quiet, n)
    let mut rows = [[0.0f64; 3]; 3];
    let mut grass = [0.0f64; 3];
    // Soot over each top: the column's sum above it (mg/L × cells).
    let mut soot = [0.0f64; 3];
    let mut mist = [0.0f64; 3];
    for z in 0..view.nz - 1 { for y in 0..view.ny { for x in 0..view.nx {
        let c = &view.cells[(z * view.ny + y) * view.nx + x];
        if c.kind == AIR || view.cells[((z + 1) * view.ny + y) * view.nx + x].kind != AIR { continue }
        let (gx, gy, gz) = (view.at[0] as i64 + x as i64, view.at[1] as i64 + y as i64, view.at[2] as i64 + z as i64);
        let (dx, dy) = (gx - f.0 as i64 - 2, gy - f.1 as i64 - 2);
        if dx.abs() <= 8 && dy.abs() <= 8 { continue } // the cleared square and 2 round it
        let Some(q) = v.quiet_light(s.sim(), gx, gy, gz) else { continue };
        let (sl, ql) = (c.light.iter().sum::<f32>() as f64, q.iter().sum::<f32>() as f64);
        let d = dx.abs().max(dy.abs());
        let r = &mut rows[if d < 16 { 0 } else if d < 24 { 1 } else { 2 }];
        r[0] += sl; r[1] += ql; r[2] += 1.0;
        soot[if d < 16 { 0 } else if d < 24 { 1 } else { 2 }] += (z + 1..view.nz).map(|k| view.cells[(k * view.ny + y) * view.nx + x].soot as f64).sum::<f64>();
        mist[if d < 16 { 0 } else if d < 24 { 1 } else { 2 }] += (z + 1..view.nz).map(|k| view.cells[(k * view.ny + y) * view.nx + x].mist as f64).sum::<f64>();
        if c.kind == POROUS { grass[0] += sl; grass[1] += ql; grass[2] += 1.0 }
    }}}
    println!("  {what}: tick {}", s.sim().world.tick);
    for (((name, r), so), mi) in ["9–15 cells out", "16–23", "24+"].iter().zip(rows.iter()).zip(soot).zip(mist) {
        println!("    {name:>14}: {:5} tops, simulation {:.4}, quiet {:.4}, ×{:.2}, soot above {:.4}, mist above {:.4}", r[2], r[0] / r[2].max(1.0), r[1] / r[2].max(1.0), r[1] / r[0].max(1e-12), so / r[2].max(1.0), mi / r[2].max(1.0));
    }
    println!("    {:>14}: {:5} tops, simulation {:.4}, quiet {:.4}, ×{:.2}", "grass only", grass[2], grass[0] / grass[2].max(1.0), grass[1] / grass[2].max(1.0), grass[1] / grass[0].max(1e-12));
}

fn main() {
    // `stone`: the same pile in stone, heated the same, kept refined with
    // no flame and no smoke (the control).
    let stone = std::env::args().any(|a| a == "stone");
    // `soot`: the clip's own run instead (its settling, 100 ticks lit before
    // the first frame, the sun setting from 8°, a frame each 2 ticks), and
    // the soot over the ground round the fire at frames 60 and 290.
    if std::env::args().any(|a| a == "soot") { return soot() }
    for e in std::env::args().skip(1).filter(|a| a != "stone") {
        let e: f64 = e.parse().unwrap();
        println!("sun {e}°");
        let mut s = Sandbox::generated(40, 7).unwrap();
        let size = s.size();
        let (cx, cy) = (size[0] as i32 / 2, size[1] as i32 / 2);
        let gz = s.ground(cx, cy);
        s.set_focus(cx, cy);
        s.set_screen(cx, cy, gz, 0, 480, 300);
        let (fx, fy) = (cx + 3, cy + 3);
        let mut torch = Vec::new();
        for y in fy - 4..fy + 8 { for x in fx - 4..fx + 8 {
            let z = s.ground(x, y);
            s.put_box(x, y, z, x, y, z, "solid", SOIL, false, 0, 10.0).unwrap();
            s.put_box(x, y, z + 1, x, y, z + 4, "air", 0, false, 0, 10.0).unwrap();
            let (i, j) = (x - fx, y - fy);
            if (0..4).contains(&i) && (0..4).contains(&j) {
                s.put_box(x, y, z + 1, x, y, z + 1, "solid", if stone { fv_core::substance::STONE } else { KINDLING }, false, 0, 15.0).unwrap();
                s.put_box(x, y, z + 2, x, y, z + 2, "solid", if stone { fv_core::substance::STONE } else if (x + y) % 2 == 0 { KINDLING } else { WOOD }, false, 0, 15.0).unwrap();
                if j == 0 || j == 3 { s.put_box(x, y, z + 3, x, y, z + 3, "solid", if stone { fv_core::substance::STONE } else { WOOD }, false, 0, 15.0).unwrap(); }
                if [(0, 0), (2, 1), (1, 3), (3, 2)].contains(&(i, j)) { torch.push((x, y, z + 1)) }
            }
        }}
        s.sim_mut().sky = sky_at(e);
        for _ in 0..8 { s.step(1); }
        measure(&mut s, (fx, fy), "laid, not lit");
        for t in 0..300 { if t < 200 { for p in &torch { s.heat(p.0, p.1, p.2, 250); } } s.step(1); }
        // Three looks a few ticks apart: the sim's dim light comes in packets.
        for k in 0..3 { if k > 0 { for _ in 0..4 { s.step(1); } } measure(&mut s, (fx, fy), "lit, 300 ticks on"); }
    }
}

/// Ground cells round the fire, by ring (0–1, 1–2, 2–4, 4–8 m from the
/// pile's centre): each refined column's soot summed up it (mg/L × m) and
/// the height above the ground its smoke reaches (the highest cell with
/// 0.001 mg/L or more), as means over the ring's refined columns.
fn soot_rings(s: &mut Sandbox, c: (f64, f64), what: &str) {
    let view = s.valley_view().unwrap();
    let mut r = [[0.0f64; 3]; 4];
    for y in 0..view.ny { for x in 0..view.nx {
        let col = |z: usize| &view.cells[(z * view.ny + y) * view.nx + x];
        let Some(g) = (0..view.nz).rev().find(|&z| col(z).kind != AIR) else { continue };
        let (gx, gy) = (view.at[0] as f64 + x as f64 + 0.5, view.at[1] as f64 + y as f64 + 0.5);
        let d = ((gx - c.0).powi(2) + (gy - c.1).powi(2)).sqrt() * 0.1;
        let Some(k) = [1.0, 2.0, 4.0, 8.0].iter().position(|&m| d < m) else { continue };
        let sum: f64 = (g + 1..view.nz).map(|z| col(z).soot as f64).sum::<f64>() * 0.1;
        let top = (g + 1..view.nz).rev().find(|&z| col(z).soot >= 0.001).map_or(0.0, |z| (z - g) as f64 * 0.1);
        r[k][0] += sum; r[k][1] += top; r[k][2] += 1.0;
    }}
    println!("{what} (tick {}):", s.sim().world.tick);
    for (name, v) in ["0–1 m", "1–2 m", "2–4 m", "4–8 m"].iter().zip(r) {
        println!("  {name}: {:4} refined columns, soot up the column {:.5} mg/L·m, smoke up to {:.2} m", v[2], v[0] / v[2].max(1.0), v[1] / v[2].max(1.0));
    }
}

fn soot() {
    let mut s = Sandbox::generated(40, 7).unwrap();
    let size = s.size();
    let (cx, cy) = (size[0] as i32 / 2, size[1] as i32 / 2);
    let gz = s.ground(cx, cy);
    s.set_focus(cx, cy);
    s.set_screen(cx, cy, gz, 0, 480, 300);
    for d in 0..25 { let (x, y) = (cx - 16 + d % 5 * 8, cy - 16 + d / 5 * 8); let z = s.ground(x, y); s.put_box(x, y, z + 3, x, y, z + 3, "air", 0, false, 0, 10.0).unwrap(); }
    let (fx, fy) = (cx + 3, cy + 3);
    let mut torch = Vec::new();
    for y in fy - 4..fy + 8 { for x in fx - 4..fx + 8 {
        let z = s.ground(x, y);
        s.put_box(x, y, z, x, y, z, "solid", SOIL, false, 0, 10.0).unwrap();
        s.put_box(x, y, z + 1, x, y, z + 4, "air", 0, false, 0, 10.0).unwrap();
        let (i, j) = (x - fx, y - fy);
        if (0..4).contains(&i) && (0..4).contains(&j) {
            s.put_box(x, y, z + 1, x, y, z + 1, "solid", KINDLING, false, 0, 15.0).unwrap();
            s.put_box(x, y, z + 2, x, y, z + 2, "solid", if (x + y) % 2 == 0 { KINDLING } else { WOOD }, false, 0, 15.0).unwrap();
            if j == 0 || j == 3 { s.put_box(x, y, z + 3, x, y, z + 3, "solid", WOOD, false, 0, 15.0).unwrap(); }
            if [(0, 0), (2, 1), (1, 3), (3, 2)].contains(&(i, j)) { torch.push((x, y, z + 1)) }
        }
    }}
    s.sim_mut().sky = sky_at(8.0);
    let pending = |s: &Sandbox| { let st = s.stats(); let i = st.find("\"pending\":").unwrap() + 10; st[i..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse::<u32>().unwrap() };
    let mut t = 0;
    while pending(&s) > 0 && t < 200 { s.step(1); t += 1 }
    let mut lit = 0;
    let mut step = |s: &mut Sandbox| { if lit < 200 { for p in &torch { s.heat(p.0, p.1, p.2, 250); } lit += 1 } s.step(1); };
    for _ in 0..100 { step(&mut s) }
    let centre = (fx as f64 + 2.0, fy as f64 + 2.0);
    let mut e = 8.0;
    for frame in 0..=290 {
        for _ in 0..2 { e -= 0.015; s.sim_mut().sky = sky_at(e); step(&mut s) }
        if frame == 60 || frame == 290 { soot_rings(&mut s, centre, &format!("frame {frame}, sun {e:.2}°")) }
    }
}
