//! Work order 9: the 3-D shower over the generated valley.
//!
//! `cargo run --release --bin shower -- [--dx 409600|102400] [--n COLUMNS] [--start 10] [--hours 6] [--seed 1] [--qmax 14] [--mom1] [--frames DIR] [--every MIN] [--water-rest] [--qc0 PPM] [--sgs PERMIL] [--no-ground] [--no-trig]`
//!
//! A closed box of air over the generator's terrain, still at the start,
//! with Weisman & Klemp's (1982) sounding (θ = 300 K + 43 K·(z/12 km)^1.25,
//! relative humidity 1 − 0.75·(z/12 km)^1.25, vapour capped at
//! `--qmax` g/kg, 14 by default). The sun heats the ground from `--start`
//! hours (local solar time). Nothing else: no scheduled rain, no bubbles.
//! Books are checked every step; the run stops on any gap.
//!
//! **Defaults at 409.6 m (decision 17.10, provisional, 8 Dec):** the ground
//! and WO13's seeded storm trigger are on (`--theat 5000 --tvap 5000 --tlen
//! 1600`), plumes and mixing off. `--no-ground` and `--no-trig` turn the
//! first two off (WO9's and WO10's runs used neither unless asked). At
//! 102.4 m nothing is on unless asked, as before.

use std::io::Write;
use std::time::Instant;
use water::air3d::{stretched_levels, Air};
use water::moist3d::Moist;
use water::press3d::Solver;
use water::shower::Shower;
use water::terrain::{generator, sample, sample_painted};
use water::Grid;

fn arg(args: &[String], k: &str) -> Option<String> { args.iter().position(|a| a == k).map(|i| args[i + 1].clone()) }

/// Weisman & Klemp (1982): θ(z) K, RH(z), z in m.
fn wk_theta(z: f64) -> f64 { if z <= 12_000.0 { 300.0 + 43.0 * (z / 12_000.0).powf(1.25) } else { 343.0 * (9.81 * (z - 12_000.0) / (1004.0 * 213.0)).exp() } }
fn wk_rh(z: f64) -> f64 { if z <= 12_000.0 { 1.0 - 0.75 * (z / 12_000.0).powf(1.25) } else { 0.25 } }

pub fn build(dx: i64, n: usize, seed: u64, start_h: f64, qmax: f64, rest: bool) -> (Shower, Vec<i64>) {
    let (sh, g, _) = build_word(dx, n, seed, start_h, qmax, rest);
    (sh, g)
}

/// `build`, with the version word of the terrain and water it sampled
/// (`water::wx14::gen_word`).
pub fn build_word(dx: i64, n: usize, seed: u64, start_h: f64, qmax: f64, rest: bool) -> (Shower, Vec<i64>, String) {
    // Terrain: the generator sampled every 102.4 m (1 024 cells of 10 cm).
    let s = (dx / 102_400) as usize;
    let gen = generator(seed);
    // Water: the painted global level by default (what the WO10 and WO13
    // references used); `--water-rest` takes the generator's water at rest.
    // WO14: the generator's water at rest is slow to sample since WO12
    // (fv-core's lake tiles: minutes for 16 km), so a sampled lattice is kept
    // in `$FV_LATTICE_CACHE` (if set) and reused; the version word is
    // recomputed from what is loaded.
    let cache = std::env::var("FV_LATTICE_CACHE").ok().map(|d| format!("{d}/lat_s{seed}_n{}_{}.bin", n * s, if rest { "rest" } else { "painted" }));
    let lat = match cache.as_ref().and_then(|p| std::fs::read(p).ok()) {
        Some(b) => {
            let v: Vec<i64> = b.chunks(8).map(|c| i64::from_le_bytes(c.try_into().unwrap())).collect();
            let m = v.len() / 2;
            println!("lattice from {}", cache.as_ref().unwrap());
            water::terrain::Lattice { n: n * s, dx: 1_024 * fv_core::substance::CELL_MM, ground: v[..m].to_vec(), water: v[m..].to_vec() }
        }
        None => {
            let lat = if rest { sample(&gen, 0, 0, n * s, 1_024) } else { sample_painted(&gen, 0, 0, n * s, 1_024) };
            if let Some(p) = &cache {
                let b: Vec<u8> = lat.ground.iter().chain(&lat.water).flat_map(|v| v.to_le_bytes()).collect();
                std::fs::write(format!("{p}.tmp"), b).unwrap();
                std::fs::rename(format!("{p}.tmp"), p).unwrap();
            }
            lat
        }
    };
    let word = water::wx14::gen_word(&lat.ground, &lat.water);
    let mut grid = Grid::from_samples(n, n, s, &lat.ground, dx, (s * s).max(1), s.max(1));
    let sample_area = 102_400i64 * 102_400;
    let mut ground = vec![0i64; n * n];
    for j in 0..n { for i in 0..n {
        let mut m = 0;
        let mut h = 0;
        for yy in 0..s { for xx in 0..s { let k = (j * s + yy) * n * s + i * s + xx; m += lat.water[k] * sample_area; h += lat.ground[k] } }
        grid.m[j * n + i] = m;
        ground[j * n + i] = h / (s * s) as i64;
    }}
    // Levels: brief 17's 24 stretched ones at 409.6 m; each split in four at 102.4 m.
    let f = 409_600 / dx;
    let dz: Vec<i64> = stretched_levels().iter().flat_map(|&d| std::iter::repeat(d / f).take(f as usize)).collect();
    let nz = dz.len();
    let solid: Vec<bool> = (0..n * n * nz).map(|i| { let (c, z) = (i / nz, i % nz); let top: i64 = dz[..z].iter().sum::<i64>() + dz[z] / 2; top < ground[c] / 1_000 }).collect();
    let th = |z_mm: f64| wk_theta(z_mm / 1000.0);
    let mut air = Air::new_sounding(n, n, dx, dz, solid, false, &th, Solver::Mg { pre: 1, post: 1 }, 1_000_000);
    air.max_iters = 8; // decision 17.7: cap at 8 cycles
    // Vapour from the sounding's relative humidity at the base state's T and p.
    let mo0 = Moist::new(&air, vec![0; nz]);
    let qv0: Vec<i64> = (0..nz).map(|k| {
        let t = (air.cpi[k] as f64 / 1004.0) * wk_theta(air.zc[k] as f64 / 1000.0); // mK: θ·π
        let qs = mo0.qsat(t as i64, k, 0) as f64; // ppb
        (wk_rh(air.zc[k] as f64 / 1000.0) * qs).min(qmax * 1e6) as i64
    }).collect();
    let mo = Moist::new(&air, qv0.clone());
    for i in 0..air.m.len() {
        if air.solid[i] { continue }
        let q = (air.m[i] as i128 * qv0[i % nz] as i128 / 1_000_000_000) as i64;
        mo.add_vapour(&mut air, i, q);
    }
    air.qbase = qv0;
    air.moist = Some(Box::new(mo));
    // Soil water from the terrain: low ground wetter (field capacity in the
    // river's valley), the highest ground at 30 % of it.
    let (hmin, hmax) = (*ground.iter().min().unwrap(), *ground.iter().max().unwrap());
    let wet: Vec<i64> = ground.iter().map(|&h| 300 + 700 * (hmax - h) / (hmax - hmin).max(1)).collect();
    let t0 = (start_h * 3_600_000.0) as i64;
    let sh = Shower::new(air, grid, &ground, &wet, 288_150, t0);
    (sh, ground, word)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dx: i64 = arg(&args, "--dx").map(|v| v.parse().unwrap()).unwrap_or(409_600);
    let n: usize = arg(&args, "--n").map(|v| v.parse().unwrap()).unwrap_or(40);
    let seed: u64 = arg(&args, "--seed").map(|v| v.parse().unwrap()).unwrap_or(1);
    let start_h: f64 = arg(&args, "--start").map(|v| v.parse().unwrap()).unwrap_or(10.0);
    let hours: f64 = arg(&args, "--hours").map(|v| v.parse().unwrap()).unwrap_or(6.0);
    let qmax: f64 = arg(&args, "--qmax").map(|v| v.parse().unwrap()).unwrap_or(14.0);
    let every_min: i64 = arg(&args, "--every").map(|v| v.parse().unwrap()).unwrap_or(10);
    let frames = arg(&args, "--frames");
    // `--save FILE`: WO13's summary (rain and cloud fields hourly, cores with
    // their peak w each minute, cloud profile), see `water::wx13`.
    // `--checkpoint DIR` (WO14): every 30 simulated minutes, write the whole
    // state to DIR/ck.bin (`water::ck`). The same command run again finds it
    // and resumes, bit for bit, as if the run had never stopped.
    let ck_dir = arg(&args, "--checkpoint");
    if let Some(d) = &ck_dir { std::fs::create_dir_all(d).unwrap() }
    let ck_bytes: Option<Vec<u8>> = ck_dir.as_ref().and_then(|d| std::fs::read(format!("{d}/ck.bin")).ok());
    // A resuming run reopens its summary at load time (below), not here.
    let mut saver = if ck_bytes.is_some() { None } else { arg(&args, "--save").map(|p| water::wx13::Saver::create(&p)) };
    let dt_max = if dx >= 409_600 { 15_000 } else { 4_000 };
    let rest = args.iter().any(|a| a == "--water-rest");
    let (mut sh, ground, word) = build_word(dx, n, seed, start_h, qmax, rest);
    // WO14: the version word of the terrain and water this run starts from.
    println!("generator word {word} (seed {seed}, water {})", if rest { "at rest" } else { "painted" });
    // `--dump-s DIR`: WO14's fields for the cloud scheme's fit (`wx14::dump_s`)
    // every 5 min from 11:00 to 11:30, or at the minutes of the day in
    // `--dump-at 750,780,810` (dumps only read the state).
    let dump_dir = arg(&args, "--dump-s");
    if let Some(d) = &dump_dir { std::fs::create_dir_all(d).unwrap() }
    let mut dump_at: Vec<i64> = match arg(&args, "--dump-at") {
        Some(v) => v.split(',').map(|x| x.parse::<i64>().unwrap() * 60_000).collect(),
        None => (0..7).map(|k| 11 * 3_600_000 + k * 300_000).collect(),
    };
    dump_at.reverse();
    if let Some(v) = arg(&args, "--qc0") { sh.air.moist.as_mut().unwrap().qc0 = v.parse().unwrap() }
    if let Some(v) = arg(&args, "--sgs") { sh.air.moist.as_mut().unwrap().sgs_width = v.parse().unwrap() }
    // `--cloud-pdf B1,B2,…`: WO14's statistical cloud scheme (`moist3d::SgsCloud`),
    // half-widths ‰ of q_s per `--cloud-bin` ‰ of z_i (100), uniform unless
    // `--cloud-tri`; z_i where θ_v first exceeds the lowest air's by `--cloud-dthv` mK (500).
    if let Some(v) = arg(&args, "--cloud-pdf") {
        let tab: Vec<i64> = v.split(',').map(|x| x.parse().unwrap()).collect();
        let bin: i64 = arg(&args, "--cloud-bin").map(|v| v.parse().unwrap()).unwrap_or(100);
        let dthv: i64 = arg(&args, "--cloud-dthv").map(|v| v.parse().unwrap()).unwrap_or(500);
        let tri = args.iter().any(|a| a == "--cloud-tri");
        println!("statistical cloud scheme on: {} PDF, half-width ‰ of q_s per {bin} ‰ of z_i {tab:?}, z_i at θ_v + {dthv} mK", if tri { "triangular" } else { "uniform" });
        let sc = water::moist3d::SgsCloud::new(&sh.air, tri, tab, bin, dthv, 500_000);
        sh.air.moist.as_mut().unwrap().sgs_cloud = Some(sc);
    }
    // `--cloud-grad C`: WO14's gradient closure for the same scheme, width
    // σ = C‰ of Δ·|∇s̄| from each cell's neighbours (fitted: 287).
    if let Some(v) = arg(&args, "--cloud-grad") {
        let c: i64 = v.parse().unwrap();
        println!("statistical cloud scheme on: uniform PDF, half-width √3·σ, σ = {c} ‰ of Δ·|∇s̄| (last step's s, neighbours in x, y, z)");
        let sc = water::moist3d::SgsCloud::gradient(&sh.air, c);
        sh.air.moist.as_mut().unwrap().sgs_cloud = Some(sc);
    }
    // `--mom1`: WO7's first-order momentum advection, for the cost trade.
    if args.iter().any(|a| a == "--mom1") { sh.air.mom2 = false }
    // `--ground`: WO10's surface energy balance, infiltration and snowmelt
    // (`ground3d`), the slab starting 2 K above the lowest air and restored
    // toward `--tdeep` °C (22 by default).
    let has = |k: &str| args.iter().any(|a| a == k);
    let default409 = dx >= 409_600; // 17.10: the ground and the trigger on at 409.6 m
    if has("--ground") || (default409 && !has("--no-ground")) {
        let td: f64 = arg(&args, "--tdeep").map(|v| v.parse().unwrap()).unwrap_or(22.0);
        let z0: i64 = arg(&args, "--z0").map(|v| v.parse().unwrap()).unwrap_or(100);
        let mut g = water::ground3d::Ground::new(&sh.air, &vec![z0; n * n], ((td + 273.15) * 1000.0) as i64);
        let a_mm2 = sh.air.dx as i128 * sh.air.dx as i128;
        for c in 0..n * n {
            let Some(i) = sh.moist().bottom[c] else { continue };
            let (ta, _) = sh.moist().temp(&sh.air, i);
            g.eg[c] = g.c_slab as i128 * a_mm2 * (ta + 2_000 - g.t_deep) as i128 / 1_000;
        }
        println!("ground on: surface energy balance, infiltration, snowmelt; deep {td} °C");
        sh.ground = Some(g);
    }
    // `--mix`: WO10's sub-grid mixing and surface drag (`mix3d`), z₀ `--z0` mm.
    if args.iter().any(|a| a == "--mix") {
        let z0: i64 = arg(&args, "--z0").map(|v| v.parse().unwrap()).unwrap_or(100);
        let mut mx = water::mix3d::Mix::new(&sh.air, &vec![z0; n * n]);
        if let Some(v) = arg(&args, "--cs") { let cs: i64 = v.parse().unwrap(); mx = mx.with_cs(&sh.air, cs) }
        if args.iter().any(|a| a == "--iso") { mx.aniso = false }
        println!("sub-grid mixing on: Smagorinsky–Lilly C_s {:.2}, Pr 1/3; drag z0 {} mm", mx.cs_milli as f64 / 1000.0, z0);
        sh.air.mix = Some(Box::new(mx));
    }
    // `--conv`: WO10's moist convection (`conv3d`), closure time `--tau` min.
    if args.iter().any(|a| a == "--conv") {
        let mut cv = water::conv3d::Conv::new(n * n);
        if let Some(t) = arg(&args, "--tau") { cv.tau_ms = (t.parse::<f64>().unwrap() * 60_000.0) as i64 }
        if let Some(e) = arg(&args, "--conv-every") { cv.every = e.parse().unwrap() }
        if let Some(v) = arg(&args, "--plume-r") { cv.plume_r_mm = v.parse().unwrap() }
        if let Some(v) = arg(&args, "--ceps") { cv.c_eps = v.parse().unwrap() }
        if args.iter().any(|a| a == "--below-base") { cv.below_base = true }
        if let Some(v) = arg(&args, "--spread") { cv.spread_mm = v.parse::<i64>().unwrap() * 1_000 }
        if let Some(v) = arg(&args, "--cin") { cv.cin_max = v.parse::<i64>().unwrap() * 1_000 }
        println!("moist convection on: τ {} min, every {} step(s)", cv.tau_ms / 60_000, cv.every);
        sh.air.conv = Some(Box::new(cv));
    }
    // `--trig`: WO13's stochastic trigger (`trig3d`): lattice `--tlen` m,
    // window `--ttau` min, heat and vapour amplitudes `--theat`/`--tvap` and
    // the plumes' excess multiplier `--tconv` (‰), seeded from `--tseed`.
    // On by default at 409.6 m (17.10) with heat and vapour 5 000 ‰ on a
    // 1.6 km lattice; `--no-trig` turns it off.
    if has("--trig") || (default409 && !has("--no-trig")) {
        let ts: u64 = arg(&args, "--tseed").map(|v| v.parse().unwrap()).unwrap_or(seed);
        let mut tg = water::trig3d::Trigger::new(n * n, water::trig3d::mix64(ts ^ 0x7417_6E1E));
        if let Some(v) = arg(&args, "--tlen") { tg.len_mm = v.parse::<i64>().unwrap() * 1_000 }
        if let Some(v) = arg(&args, "--ttau") { tg.tau_ms = v.parse::<i64>().unwrap() * 60_000 }
        tg.a_heat = 5_000; tg.a_vap = 5_000; // 17.10
        if let Some(v) = arg(&args, "--theat") { tg.a_heat = v.parse().unwrap() }
        if let Some(v) = arg(&args, "--tvap") { tg.a_vap = v.parse().unwrap() }
        if let Some(v) = arg(&args, "--tconv") { tg.a_conv = v.parse().unwrap() }
        if let Some(v) = arg(&args, "--tevery") { tg.every = v.parse().unwrap() }
        if args.iter().any(|a| a == "--tbilinear") { tg.smooth = false }
        if let Some(v) = arg(&args, "--tw") { tg.a_w = v.parse().unwrap() }
        if let Some(v) = arg(&args, "--tdepth") { tg.depth_mm = v.parse::<i64>().unwrap() * 1_000 }
        println!("stochastic trigger on: lattice {} m, window {} min, heat {}‰, vapour {}‰, plume excess {}‰, w {}‰, depth {} m", tg.len_mm / 1_000, tg.tau_ms / 60_000, tg.a_heat, tg.a_vap, tg.a_conv, tg.a_w, tg.depth_mm / 1_000);
        sh.trig = Some(tg);
    }
    let nz = sh.air.nz;
    let km2 = (n as f64 * dx as f64 / 1e6).powi(2);
    println!("shower: {n}² columns of {} m ({km2:.0} km²), {nz} levels, seed {seed}, start {start_h} h, {hours} h, sounding Weisman & Klemp 1982 (q_v ≤ {qmax} g/kg)", dx as f64 / 1000.0);
    println!("ground {:.0}..{:.0} m; solid cells {}", *ground.iter().min().unwrap() as f64 / 1e6, *ground.iter().max().unwrap() as f64 / 1e6, sh.air.solid.iter().filter(|&&s| s).count());
    let (mut m0, mut e0, _) = sh.air.total();
    let mut w_total0 = sh.air_water() + sh.ground_water();
    let mut gw0 = sh.ground_water();
    let mut aw0 = sh.air_water();
    let mut fe0 = sh.ground_energy();
    let end = sh.t + (hours * 3_600_000.0) as i64;
    let mut next_report = sh.t;
    let mut next_save = sh.t + 3_600_000;
    if let Some(sv) = saver.as_mut() { sv.raw(&format!("grid {dx} {n} {nz}")); sv.raw(&format!("args {}", args[1..].join(" "))); sv.raw(&format!("genword {word} {}", if rest { "rest" } else { "painted" })) }
    let mut frame = 0usize;
    if let Some(d) = &frames { std::fs::create_dir_all(d).unwrap() }
    let wall = Instant::now();
    let mut first_cloud: Option<i64> = None;
    let mut first_rain: Option<i64> = None;
    let mut steps = 0u64;
    let mut ns_steps = 0u128;
    let mut max_cap = 0u32;
    let mut rain_frame = vec![0i64; n * n];
    let mut rain_total = vec![0i64; n * n];
    let (mut core_n, mut core_area, mut core_samples) = (0f64, 0f64, 0u64);
    let mut next_ck = sh.t + 1_800_000;
    let mut wall_before = 0u128; // ns of wall time before this process (resumed runs)
    if let Some(bytes) = &ck_bytes {
        use water::ck::Ck;
        let r = &mut &bytes[..];
        sh.take(r);
        let mut save_len = 0u64;
        m0.take(r); e0.take(r); w_total0.take(r); gw0.take(r); aw0.take(r); fe0.take(r);
        next_report.take(r); next_save.take(r); next_ck.take(r); frame.take(r);
        Ck::take(&mut first_cloud, r); Ck::take(&mut first_rain, r); steps.take(r); ns_steps.take(r); max_cap.take(r);
        rain_frame.take(r); rain_total.take(r); core_n.take(r); core_area.take(r); core_samples.take(r);
        dump_at.take(r); wall_before.take(r); save_len.take(r);
        assert!(r.is_empty(), "checkpoint: bytes left over");
        saver = arg(&args, "--save").map(|p| water::wx13::Saver::resume(&p, save_len));
        println!("resumed from {}/ck.bin at {}", ck_dir.as_ref().unwrap(), hm(sh.t));
    }
    while sh.t < end {
        let dt = sh.air.max_dt(dt_max).min(end - sh.t);
        let ts = Instant::now();
        sh.step(dt);
        ns_steps += ts.elapsed().as_nanos();
        steps += 1;
        max_cap = max_cap.max(sh.air.last.iters);
        for (c, l) in sh.moist().landed.iter().enumerate() { rain_frame[c] += l.0; rain_total[c] += l.0 }
        // ---- books, every step ----
        let mo = sh.moist().books;
        let (m, e, aw) = sh.air.total();
        assert_eq!(m, m0, "air mass");
        assert_eq!(e + sh.air.books.work, e0 + mo.from_surface_e - mo.to_ground_e, "air energy");
        assert_eq!(aw, aw0 + mo.from_surface_m - mo.to_ground_m, "air water");
        let b = sh.books;
        assert_eq!(sh.ground_water(), gw0 + b.landed_m - sh.evaporated(), "ground water");
        assert_eq!(aw + sh.ground_water(), w_total0, "total water across air and ground");
        assert_eq!(sh.ground_energy(), fe0 + sh.ground_energy_booked(), "ground enthalpy");
        assert_eq!(mo.to_ground_m, b.landed_m, "landed = left the air");
        assert!(sh.air.m.iter().zip(&sh.air.solid).all(|(&v, &s)| s || v > 0), "a cell emptied of air");
        assert!(sh.air.q.iter().chain(&sh.air.qc).chain(&sh.air.qr).all(|&v| v >= 0), "negative water in the air");
        assert!(sh.grid.m.iter().chain(&sh.soil.w).chain(&sh.frost.snow).all(|&v| v >= 0), "negative water on the ground");
        let qcmax = sh.air.qc.iter().zip(&sh.air.m).map(|(&c, &m)| if m > 0 { c as i128 * 1_000_000 / m as i128 } else { 0 }).max().unwrap();
        if first_cloud.is_none() && qcmax >= 100 { first_cloud = Some(sh.t); println!("first cloud (q_c ≥ 0.1 g/kg) at {}", hm(sh.t)) }
        if let Some(d) = &dump_dir {
            if dump_at.last().is_some_and(|&t| sh.t >= t) {
                water::wx14::dump_s(&sh.air, sh.moist(), sh.t, &format!("{d}/s_{}.bin", sh.t / 60_000));
                println!("dumped s at {}", hm(sh.t));
                dump_at.pop();
            }
        }
        if first_rain.is_none() && mo.to_ground_m > 0 { first_rain = Some(sh.t); println!("first precipitation on the ground at {}", hm(sh.t)) }
        // Updraft cores at ~3 km every simulated minute after 11:00 (report only).
        if sh.t >= 11 * 3_600_000 && sh.t / 60_000 != (sh.t - dt) / 60_000 {
            let cs = water::wx13::cores(&sh.air, 3_000_000, 1_000);
            let cells: usize = cs.iter().map(|c| c.0).sum();
            core_n += cs.len() as f64; core_area += cells as f64 * (sh.air.dx as f64 / 1e6).powi(2); core_samples += 1;
            if let Some(sv) = saver.as_mut() {
                let mut v = vec![cs.len() as i64, cells as i64];
                v.extend(cs.iter().map(|c| c.1));
                sv.line("cores", sh.t, &v);
                let f = (409_600 / dx) as usize;
                if f > 1 {
                    let c4 = water::wx13::cores_coarse(&sh.air, 3_000_000, 1_000, f);
                    let mut v = vec![c4.len() as i64, c4.iter().map(|c| c.0).sum::<usize>() as i64];
                    v.extend(c4.iter().map(|c| c.1));
                    sv.line("cores4", sh.t, &v);
                }
            }
        }
        if let Some(sv) = saver.as_mut() {
            if sh.t >= next_save || sh.t >= end {
                next_save += 3_600_000;
                sv.line("rain", sh.t, &rain_total);
                sv.line("cwp", sh.t, &water::wx13::cwp(&sh.air));
                let p: Vec<i64> = water::wx13::cloud_profile(&sh.air).iter().flat_map(|&(z, c, q)| [z, c, q]).collect();
                sv.line("cloudprof", sh.t, &p);
                for rhc in [800, 900, 950] {
                    let p: Vec<i64> = water::wx13::cloud_profile_rh(&sh.air, rhc).iter().flat_map(|&(z, c, q)| [z, c, q]).collect();
                    sv.line(&format!("cloudrh{rhc}"), sh.t, &p);
                }
                if dx < 409_600 {
                    let p: Vec<i64> = water::wx13::cloud_profile_coarse(&sh.air, (409_600 / dx) as usize).iter().flat_map(|&(z, c, q)| [z, c, q]).collect();
                    sv.line("cloudprof4", sh.t, &p);
                }
                sv.line("onset", first_cloud.unwrap_or(-1), &[first_rain.unwrap_or(-1)]);
                sv.flush();
            }
        }
        if sh.t >= next_report {
            next_report += every_min * 60_000;
            let cloud: i128 = sh.air.qc.iter().map(|&v| v as i128).sum();
            let prec: i128 = sh.air.qr.iter().map(|&v| v as i128).sum();
            let wmax = *sh.air.w.iter().max().unwrap() as f64 / 1000.0;
            let a_km2 = km2 * 1e6; // m²
            let mm = |ug: i128| ug as f64 / 1e9 / a_km2; // µg → mm over the domain
            let wet = (0..n * n).filter(|&c| sh.grid.m[c] > 0 || sh.frost.snow[c] > 0).count();
            let snow: i128 = sh.frost.snow.iter().map(|&v| v as i128).sum();
            println!("{} dt {:>5} ms  w max {:5.1} m/s  q_c max {:5.2} g/kg  cloud {:.3} mm  precip aloft {:.3} mm  landed {:.3} mm (snow {:.3})  evaporated {:.3} mm  wet columns {}  solve {:.2} cycles/step  {:.0} ns/cell-step",
                hm(sh.t), dt, wmax, qcmax as f64 / 1000.0, mm(cloud), mm(prec), mm(b.landed_m), mm(snow), mm(sh.evaporated()), wet,
                sh.air.iters_total as f64 / sh.air.steps as f64, ns_steps as f64 / steps as f64 / (n * n * nz) as f64);
        }
        if let Some(d) = &frames {
            if sh.t >= (frame as i64 + 1) * 120_000 + (start_h * 3_600_000.0) as i64 - 120_000 {
                write_frame(&sh, &ground, &rain_frame, &format!("{d}/{:05}.ppm", frame));
                rain_frame.iter_mut().for_each(|v| *v = 0);
                frame += 1;
            }
        }
        if let Some(d) = &ck_dir {
            if sh.t >= next_ck && sh.t < end {
                use water::ck::Ck;
                next_ck += 1_800_000;
                let mut w = Vec::with_capacity(1 << 28);
                sh.put(&mut w);
                for v in [&m0, &e0, &w_total0, &gw0, &aw0, &fe0] { v.put(&mut w) }
                next_report.put(&mut w); next_save.put(&mut w); next_ck.put(&mut w); frame.put(&mut w);
                first_cloud.put(&mut w); first_rain.put(&mut w); steps.put(&mut w); ns_steps.put(&mut w); max_cap.put(&mut w);
                rain_frame.put(&mut w); rain_total.put(&mut w); core_n.put(&mut w); core_area.put(&mut w); core_samples.put(&mut w);
                dump_at.put(&mut w); (wall_before + wall.elapsed().as_nanos()).put(&mut w);
                let save_len = saver.as_mut().map_or(0, |sv| { sv.flush(); sv.len() });
                save_len.put(&mut w);
                // Write beside, then rename: a restart mid-write leaves the old one.
                std::fs::write(format!("{d}/ck.tmp"), &w).unwrap();
                std::fs::rename(format!("{d}/ck.tmp"), format!("{d}/ck.bin")).unwrap();
                println!("checkpoint at {} ({:.0} MB)", hm(sh.t), w.len() as f64 / 1e6);
            }
        }
    }
    let cells = (n * n * nz) as f64;
    let ns_cell = ns_steps as f64 / steps as f64 / cells;
    let dt_mean = (sh.t - (start_h * 3_600_000.0) as i64) as f64 / steps as f64;
    let per_tick_km2 = ns_steps as f64 / steps as f64 / km2 * 50.0 / dt_mean / 1000.0; // µs per km² per 50 ms tick
    let ns_moist = sh.moist().ns.get() as f64 / steps as f64 / cells;
    let ns_conv = sh.air.conv.as_ref().map_or(0, |c| c.ns) as f64 / steps as f64 / cells;
    if let Some(g) = &sh.ground {
        let gb = g.books; let a = km2 * 1e6; let mm = |ug: i128| ug as f64 / 1e9 / a;
        let wm2 = |uj: i128| uj as f64 / 1e6 / a / ((sh.t - (start_h * 3_600_000.0) as i64) as f64 / 1000.0);
        println!("ground: net radiation {:.0} W/m², sensible {:.0} W/m², latent {:.0} W/m², to the deep {:.0} W/m² (means); evaporated {:.2} mm, dew {:.3} mm, snow melted {:.3} mm, infiltrated {:.2} mm, surface {:.1}..{:.1} °C now; {:.0} ns per cell-step",
            wm2(gb.rad_in), wm2(gb.sensible), wm2(gb.evap_m * 2_450), wm2(gb.to_deep), mm(gb.evap_m), mm(gb.dew_m), mm(gb.melt_m), mm(sh.soil.books.infiltrated),
            *g.ts.iter().min().unwrap() as f64 / 1000.0 - 273.15, *g.ts.iter().max().unwrap() as f64 / 1000.0 - 273.15, g.ns as f64 / steps as f64 / cells);
    }
    // z_i is the height table's; the gradient closure doesn't find it.
    if let Some(sc) = sh.moist().sgs_cloud.as_ref().filter(|sc| sc.grad_c == 0) {
        let mut z: Vec<i64> = sc.zi.clone(); z.sort();
        println!("cloud scheme: z_i at the end p10 {:.2}, median {:.2}, p90 {:.2} km", z[z.len() / 10] as f64 / 1e6, z[z.len() / 2] as f64 / 1e6, z[z.len() * 9 / 10] as f64 / 1e6);
    }
    if let Some(tg) = &sh.trig { println!("trigger: {:.1} ns per cell-step (in the surface's share below); moved heat {:.3} GJ, vapour {:.1} t", tg.ns as f64 / steps as f64 / cells, tg.books.heat as f64 / 1e15, tg.books.vapour as f64 / 1e12) }
    if let Some(mx) = &sh.air.mix { println!("mixing: {:.0} ns per cell-step (in the dynamics' share below); faces at the ν cap {}", mx.ns as f64 / steps as f64 / cells, mx.capped) }
    if let Some(cv) = &sh.air.conv { let b = cv.books; println!("convection: {ns_conv:.0} ns per cell-step (in the dynamics' share below); lifted {:.1} t, rained out {:.1} t, plume column-calls: dry {}, moist {}", b.lifted as f64 / 1e12, b.rain as f64 / 1e12, b.dry, b.moist) }
    let ns_solve = sh.air.ns_solve as f64 / steps as f64 / cells;
    let ns_air = sh.air.ns_total as f64 / steps as f64 / cells - ns_moist;
    let mo = sh.moist().books;
    if let Some(sv) = saver.as_mut() {
        sv.raw(&format!("cost {ns_cell:.1} {per_tick_km2:.4}"));
        // WO14: process totals, µg (condensed is the cloud scheme's gate).
        sv.raw(&format!("processes {} {} {} {} {} {}", mo.condensed, mo.cloud_evap, mo.auto, mo.accr, mo.rain_evap, sh.books.landed_m));
        sv.flush()
    }
    println!("done: {steps} steps (mean {:.1} s), wall {:.1} s; {:.0} ns per cell-step; {:.3} µs per km² per 50 ms tick; solve {:.2} cycles/step (max {max_cap}); books exact every step",
        dt_mean / 1000.0, (wall_before + wall.elapsed().as_nanos()) as f64 / 1e9, ns_cell, per_tick_km2, sh.air.iters_total as f64 / sh.air.steps as f64);
    println!("per cell-step: pressure solve {ns_solve:.0} ns, rest of the dynamics {:.0} ns, moisture (buoyancy, saturation, Kessler, fall) {ns_moist:.0} ns, surface and ground {:.0} ns", ns_air - ns_solve, ns_cell - ns_air - ns_moist);
    println!("processes (t): condensed {:.1}, cloud re-evaporated {:.1}, autoconverted {:.1}, accreted {:.1}, precipitation evaporated {:.1}, landed {:.1} (snow {:.1}), evaporated from the ground {:.1}",
        mo.condensed as f64 / 1e12, mo.cloud_evap as f64 / 1e12, mo.auto as f64 / 1e12, mo.accr as f64 / 1e12, mo.rain_evap as f64 / 1e12, sh.books.landed_m as f64 / 1e12, sh.books.landed_snow_m as f64 / 1e12, sh.evaporated() as f64 / 1e12);
    if core_n > 0.0 {
        let a_mean = core_area / core_n; // km²
        println!("updraft cores at 3 km (w > 1 m/s, 11:00 on, each minute): {:.1} per 100 km², mean area {:.2} km², equivalent diameter {:.2} km ({:.1} columns)",
            core_n / core_samples as f64 / km2 * 100.0, a_mean, 2.0 * (a_mean / std::f64::consts::PI).sqrt(), 2.0 * (a_mean / std::f64::consts::PI).sqrt() / (dx as f64 / 1e6));
    }
    // Where the rain fell, and what is left aloft.
    let a_m2 = (dx as f64 / 1000.0).powi(2);
    let mut mm: Vec<f64> = rain_total.iter().map(|&v| v as f64 / 1e9 / a_m2).collect();
    mm.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let wet = mm.iter().filter(|&&v| v >= 0.1).count();
    println!("rain on the ground: max {:.1} mm, median {:.2} mm, columns with ≥ 0.1 mm {} of {} ({:.0} %)", mm[mm.len() - 1], mm[mm.len() / 2], wet, mm.len(), 100.0 * wet as f64 / mm.len() as f64);
    let a = &sh.air;
    let mo = sh.moist();
    // The lowest levels (WO10 item 4: does evaporation pool at the ground?).
    let low: Vec<String> = (0..6.min(nz)).map(|z| {
        let cells: Vec<usize> = (0..n * n).map(|c| c * nz + z).filter(|&i| !a.solid[i]).collect();
        let md: f64 = cells.iter().map(|&i| a.m[i] as f64).sum();
        let qv = cells.iter().map(|&i| a.q[i] as f64).sum::<f64>() / md * 1000.0;
        format!("{:.0} m {:.2}", a.zc[z] as f64 / 1000.0, qv)
    }).collect();
    println!("lowest levels at the end, domain-mean q_v g/kg: {}", low.join(" | "));
    println!("profile at the end (domain means): z km | q_v g/kg | q_c g/kg | precip g/kg | ice share | T °C");
    for z in (0..nz).step_by((nz / 12).max(1)) {
        let cells: Vec<usize> = (0..n * n).map(|c| c * nz + z).filter(|&i| !a.solid[i]).collect();
        let md: f64 = cells.iter().map(|&i| a.m[i] as f64).sum();
        let s = |v: &Vec<i64>| cells.iter().map(|&i| v[i] as f64).sum::<f64>() / md * 1000.0;
        let (tsum, fsum) = cells.iter().fold((0.0, 0.0), |(t, f), &i| { let (tt, ff) = mo.temp(a, i); (t + tt as f64, f + ff as f64) });
        println!("{:5.2} | {:6.2} | {:6.3} | {:6.3} | {:5.2} | {:6.1}", a.zc[z] as f64 / 1e6, s(&a.q), s(&a.qc), s(&a.qr), fsum / cells.len() as f64 / 1000.0, tsum / cells.len() as f64 / 1000.0 - 273.15);
    }
}

fn hm(t: i64) -> String { format!("{:02}:{:02}", t / 3_600_000, t / 60_000 % 60) }

/// A frame: left, a vertical west–east cut through the row with the most
/// condensate (cloud white, rain blue, snow and ice pale; intensities on a
/// square-root scale); right, the view from above: terrain, standing water
/// darkening it, rain reaching the ground since the last frame in bright
/// blue, and cloud (its water path) in white over it.
fn write_frame(sh: &Shower, ground: &[i64], rain: &[i64], path: &str) {
    let a = &sh.air;
    let (n, nz) = (a.nx, a.nz);
    let mo = sh.moist();
    let px = (480 / n).max(1);
    let h = n * px;
    let ztop: i64 = a.dz.iter().sum();
    let w = n * px * 2 + 8;
    let mut img = vec![[20u8, 20, 20]; w * h];
    let a_m2 = (a.dx as f64 / 1000.0).powi(2);
    let path_of = |i: usize, j: usize, f: &dyn Fn(usize) -> i64| -> f64 { (0..nz).map(|z| f(a.ci(i, j, z)) as f64).sum::<f64>() / 1e9 / a_m2 };
    let y = (0..n).max_by_key(|&j| (0..n).map(|i| (path_of(i, j, &|c| a.qc[c] + a.qr[c]) * 1e6) as i64).sum::<i64>()).unwrap();
    for x in 0..n { for z in 0..nz {
        let i = a.ci(x, y, z);
        let z0: i64 = a.dz[..z].iter().sum();
        let (r0, r1) = ((h as i64 - (z0 + a.dz[z]) * h as i64 / ztop) as usize, (h as i64 - z0 * h as i64 / ztop) as usize);
        let col = if a.solid[i] { [90, 70, 40] } else {
            let md = a.m[i].max(1) as f64;
            let qc = a.qc[i] as f64 / md * 1000.0; // g/kg
            let qr = a.qr[i] as f64 / md * 1000.0;
            let (_, f) = mo.temp(a, i);
            let ice = f as f64 / 1000.0;
            // Resolved cloud only: the plumes (`conv3d`) are not drawn (WO10
            // tried it: active in nearly every column, they read as an overcast).
            let cl = (qc / 0.5).min(1.0).sqrt();
            let pr = (qr / 1.0).min(1.0).sqrt();
            let sky = [105.0, 150.0, 215.0];
            let cloud = [250.0 - 15.0 * ice, 250.0, 252.0];
            let mut c = [0.0; 3];
            for k in 0..3 { c[k] = sky[k] * (1.0 - cl) + cloud[k] * cl }
            let prc = [40.0 + 170.0 * ice, 70.0 + 150.0 * ice, 170.0 + 70.0 * ice];
            for k in 0..3 { c[k] = c[k] * (1.0 - 0.75 * pr) + prc[k] * 0.75 * pr }
            [c[0] as u8, c[1] as u8, c[2] as u8]
        };
        for r in r0..r1.min(h) { for xx in 0..px { img[r * w + x * px + xx] = col } }
    }}
    let (hmin, hmax) = (*ground.iter().min().unwrap(), *ground.iter().max().unwrap());
    let ox = n * px + 8;
    let sc = h / n;
    for j in 0..n { for i in 0..n {
        let c = j * n + i;
        let g = (ground[c] - hmin) as f64 / (hmax - hmin).max(1) as f64;
        let mut col = [80.0 + 80.0 * g, 120.0 + 50.0 * g, 55.0 + 35.0 * g];
        let depth_mm = sh.grid.m[c] as f64 / 1e9 / a_m2; // kg/m² = mm
        let wv = (depth_mm / 5.0).min(1.0).sqrt();
        for k in 0..3 { col[k] = col[k] * (1.0 - 0.75 * wv) + [35.0, 55.0, 95.0][k] * 0.75 * wv }
        if sh.frost.snow[c] > 0 { col = [235.0, 240.0, 250.0] }
        let rr_mm = rain[c] as f64 / 1e9 / a_m2; // mm since the last frame
        let rv = (rr_mm / 1.0).min(1.0).sqrt();
        for k in 0..3 { col[k] = col[k] * (1.0 - 0.8 * rv) + [60.0, 140.0, 255.0][k] * 0.8 * rv }
        let cwp = path_of(i, j, &|c| a.qc[c]); // kg/m²
        let cl = (cwp / 0.3).min(1.0).sqrt();
        for k in 0..3 { col[k] = col[k] * (1.0 - 0.85 * cl) + 248.0 * 0.85 * cl }
        let rr = h - (j + 1) * sc;
        for r in rr..rr + sc { for xx in 0..sc { if ox + i * sc + xx < w { img[r * w + ox + i * sc + xx] = [col[0] as u8, col[1] as u8, col[2] as u8] } } }
    }}
    let r = h - (y + 1) * sc + sc / 2;
    for x in ox..w { if x % 6 < 3 { img[r * w + x] = [255, 80, 80] } }
    let mut f = std::fs::File::create(path).unwrap();
    write!(f, "P6\n{w} {h}\n255\n").unwrap();
    let bytes: Vec<u8> = img.iter().flat_map(|p| p.iter().cloned()).collect();
    f.write_all(&bytes).unwrap();
}
