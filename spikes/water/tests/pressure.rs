//! Pressure in the layered columns: U-tube, siphon, sealed water, Torricelli,
//! and air trapped in a cave. Results: `results/pressure.md`.
//!
//! Scenes are vertical slices one column (10 cm) wide unless said, with
//! 10 cm layers: `open(x, k)` says which cells are open.

use water::layers::Layered;

const CELL: i64 = 100_000; // µm
const G: f64 = 9.81;

fn slice(nx: usize, nz: usize, open: impl Fn(usize, usize) -> bool) -> Layered {
    Layered::from_solid(nx, 1, nz, 100, CELL, 0, move |x, _, k| !open(x, k))
}

/// Fills the span holding (x, z) to its ceiling.
fn prime(w: &mut Layered, x: usize, z: i64) { let s = w.span_at(x, 0, z).unwrap(); w.m[s] = w.cap(s) }
/// Sets the span holding (x, z) to a level (µm).
fn set_level(w: &mut Layered, x: usize, z: i64, level: i64) { let s = w.span_at(x, 0, z).unwrap(); w.m[s] = (level - w.spans[s].floor) * w.area() }
fn books(w: &Layered, total0: i128) {
    assert_eq!(w.total(), total0 + w.added, "books");
    assert_eq!(w.negative, 0, "negative");
    assert_eq!(w.overfull, 0, "overfull");
}
fn mm(um: i64) -> f64 { um as f64 / 1e3 }

// ---------------------------------------------------------------- U-tube

/// Two shafts (one column each, open to the sky, floor at 10 cm) joined at
/// the bottom by a full pipe 10 cm high and `NP` columns long.
const NP: usize = 30;
fn u_tube() -> Layered {
    let mut w = slice(NP + 2, 12, |x, k| k >= 1 && (x == 0 || x == NP + 1 || k == 1));
    for x in 1..=NP { prime(&mut w, x, 150_000) }
    set_level(&mut w, 0, 150_000, 700_000);
    set_level(&mut w, NP + 1, 150_000, 300_000);
    w
}

#[test]
fn a_u_tube_levels_out_and_oscillates() {
    // Nearly frictionless: Manning n = 0 (the pipe), so only the scheme damps.
    for energy in [true, false] {
        let mut w = u_tube();
        w.n_milli = 0;
        w.energy_contraction = energy;
        let total0 = w.total();
        let (l, r) = (w.span_at(0, 0, 150_000).unwrap(), w.span_at(NP + 1, 0, 150_000).unwrap());
        let (mut t, mut prev) = (0i64, w.level(l) - w.level(r));
        let mut cross: Vec<f64> = Vec::new();
        let mut peaks: Vec<i64> = Vec::new();
        let mut peak = 0i64;
        while t < 20_000 {
            let dt = w.cfl_ms().min(20);
            w.step(dt);
            t += dt;
            let d = w.level(l) - w.level(r);
            peak = peak.max(d.abs());
            if (d > 0) != (prev > 0) && d != 0 {
                cross.push((t - dt) as f64 + dt as f64 * prev as f64 / (prev - d) as f64);
                peaks.push(peak);
                peak = 0;
            }
            prev = d;
        }
        books(&w, total0);
        let halves: Vec<f64> = cross.windows(2).map(|c| c[1] - c[0]).collect();
        let period = 2.0 * halves.iter().take(6).sum::<f64>() / halves.len().min(6) as f64 / 1e3;
        let lh = (NP + 1) as f64 * 0.1;
        let legs = 2.0 * (0.5 - 0.15);
        let th = |l: f64| 2.0 * std::f64::consts::PI * (l / (2.0 * G)).sqrt();
        eprintln!("u-tube (energy_contraction {energy}): period {period:.3} s over {} half-periods; theory 2π√(L/2g): L = {:.1} m along the tube {:.3} s, L = {lh:.1} m horizontal only {:.3} s; swing (mm) {:?}",
            halves.len().min(6), lh + legs, th(lh + legs), th(lh), peaks.iter().take(6).map(|&p| p / 1_000).collect::<Vec<_>>());
        eprintln!("  solve: {:.2} sweeps per region-step, max {}, capped {}; cut {} links {:.3e} of {:.3e} µg solved", w.pstats.sweeps as f64 / w.pstats.regions as f64, w.pstats.max_sweeps, w.pstats.capped, w.pstats.cut_links, w.pstats.cut_mass as f64, w.pstats.p_flux as f64);
        assert!(halves.len() >= 4, "it oscillates");
        assert!((period / th(lh) - 1.0).abs() < 0.1, "period within 10 % of the model's own inertia (horizontal pipe)");
    }
    // With friction (Manning n = 0.035) it settles to one level, the mean.
    // Manning friction is quadratic, so the last centimetres of swing die
    // slowly (amplitude ~ 1/t): average over the last 25 s (10 periods).
    let mut w = u_tube();
    let total0 = w.total();
    let (l, r) = (w.span_at(0, 0, 150_000).unwrap(), w.span_at(NP + 1, 0, 150_000).unwrap());
    w.advance(575_000);
    let (mut sl, mut sr, mut swing) = (0i64, 0i64, 0i64);
    for _ in 0..250 { w.advance(100); sl += w.level(l); sr += w.level(r); swing = swing.max((w.level(l) - w.level(r)).abs()) }
    let (ml, mr) = (sl / 250, sr / 250);
    books(&w, total0);
    eprintln!("u-tube, n = 0.035, 575–600 s: mean levels left {:.3} mm, right {:.3} mm (exact mean 500 mm); swing still ±{:.1} mm", mm(ml), mm(mr), mm(swing) / 2.0);
    assert!((ml - mr).abs() <= 1_000, "mean levels equal within 1 mm");
    assert!((ml + mr - 1_000_000).abs() <= 2_000);
    assert!(swing < 20_000);
    // Without pressure the full pipe passes nothing.
    let mut w = u_tube();
    w.pressure = false;
    w.advance(30_000);
    eprintln!("u-tube without pressure after 30 s: left {:.1} mm, right {:.1} mm", mm(w.level(l)), mm(w.level(r)));
    assert!(w.level(l) - w.level(r) > 300_000, "without pressure it can't level out");
}

// ---------------------------------------------------------------- siphon

/// A tank 4 m long (x 1..=40), floor at 0.5 m, water to 1.3 m. A pipe 10 cm
/// high from its bottom (x 41, 0.5–0.6 m) up a riser (x 42) to a crest
/// (x 43–44) at 1.5–1.6 m, down (x 45) to an outlet (x 46) at 0.7–0.8 m,
/// which pours freely into a pit (x 47..100, floor 0.1 m).
pub fn siphon_scene() -> Layered {
    let open = |x: usize, k: usize| match x {
        0 => false,
        1..=40 => k >= 5,
        41 => k == 5,
        42 => (5..=15).contains(&k),
        43 | 44 => k == 15,
        45 => (7..=15).contains(&k),
        46 => k == 7,
        _ => k >= 1,
    };
    let mut w = slice(100, 22, open);
    for (x, z) in [(41, 550_000), (42, 550_000), (43, 1_550_000), (44, 1_550_000), (45, 750_000), (46, 750_000)] { prime(&mut w, x, z) }
    for x in 1..=40 { set_level(&mut w, x, 550_000, 1_300_000) }
    w
}
pub const OUTLET_MID: i64 = 750_000;
pub const CREST_FLOOR: i64 = 1_500_000;

fn tank_level(w: &Layered) -> i64 { (1..=40).map(|x| w.level(w.span_at(x, 0, 550_000).unwrap())).sum::<i64>() / 40 }

#[test]
fn a_siphon_drains_a_tank_to_its_outlet_over_a_higher_crest() {
    let mut w = siphon_scene();
    let total0 = w.total();
    let crest = w.span_at(43, 0, 1_550_000).unwrap();
    let (mut t, mut max_tank, mut min_crest_head) = (0i64, 0i64, i64::MAX);
    let mut broke: Option<(i64, i64)> = None;
    let mut vents_before = 0;
    let mut log = Vec::new();
    while t < 180_000 {
        let dt = w.cfl_ms().min(50);
        w.step(dt);
        t += dt;
        let tl = tank_level(&w);
        max_tank = max_tank.max(tl);
        if broke.is_none() {
            vents_before = w.pstats.vented;
            min_crest_head = min_crest_head.min(w.head[crest]);
            // Primed while the outlet runs full under pressure.
            if !w.pressurised(crest) { broke = Some((t, tl)) }
        }
        if t % 10_000 < dt { log.push((t / 1_000, mm(tl))) }
    }
    books(&w, total0);
    let (tb, lb) = broke.expect("the siphon stops");
    let fin = tank_level(&w);
    eprintln!("siphon: tank {log:?}");
    eprintln!("siphon: stopped at {:.1} s with the tank at {:.1} mm (outlet mid-height {:.0} mm, opening 700–800 mm); after the up-leg drained back, {:.1} mm; tank never above {:.1} mm, crest floor {:.0} mm; lowest crest head {:.1} mm (crest ceiling 1600 mm: suction {:.0} mm)",
        tb as f64 / 1e3, mm(lb), mm(OUTLET_MID), mm(fin), mm(max_tank), mm(CREST_FLOOR), mm(min_crest_head), mm(1_600_000 - min_crest_head));
    eprintln!("  solve: {:.2} sweeps per region-step, max {}, capped {}, vented {} ({} before it stopped); cut {} links, {:.3e} of {:.3e} µg solved; strict {}", w.pstats.sweeps as f64 / w.pstats.regions.max(1) as f64, w.pstats.max_sweeps, w.pstats.capped, w.pstats.vented, vents_before, w.pstats.cut_links, w.pstats.cut_mass as f64, w.pstats.p_flux as f64, w.pstats.strict);
    assert!(max_tank < CREST_FLOOR, "the crest stays above the tank's water");
    assert!(min_crest_head < 1_500_000, "the crest is under suction");
    assert!((700_000..=800_000).contains(&lb), "stops with the tank within the outlet's opening");
    assert!((700_000..=800_000).contains(&fin), "and stays there (the up-leg's water returns to it)");

    // Bit-identical when run again.
    let mut w2 = siphon_scene();
    let mut t2 = 0;
    while t2 < 180_000 { let dt = w2.cfl_ms().min(50); w2.step(dt); t2 += dt }
    assert!(w2.m == w.m && w2.u == w.u && w2.head == w.head, "deterministic");

    // Control: the same scene without pressure.
    let mut w = siphon_scene();
    w.pressure = false;
    w.advance(60_000);
    eprintln!("siphon without pressure: tank {:.1} mm after 60 s (started at 1300)", mm(tank_level(&w)));
    assert!(tank_level(&w) >= 1_300_000, "without pressure the tank can't drain over the crest");
}

// ---------------------------------------------------------------- sealed

#[test]
fn water_sealed_in_a_full_space_stays_put() {
    // An irregular sealed space, 8 × 6 columns: floors and ceilings that step
    // about, two pillars, and a slab splitting two columns into two storeys.
    let open = |x: usize, y: usize, k: usize| {
        if !(1..7).contains(&x) || !(1..5).contains(&y) { return false }
        if (x, y) == (3, 2) || (x, y) == (4, 3) { return false }
        if (x == 5 || x == 2) && y == 1 && k == 4 { return false }
        let floor = 1 + (x + 2 * y) % 3;
        let ceil = 6 + (x * y) % 3;
        k >= floor && k < ceil
    };
    for pressure in [true, false] {
        let mut w = Layered::from_solid(8, 6, 10, 100, CELL, 0, |x, y, k| !open(x, y, k));
        w.pressure = pressure;
        for s in 0..w.spans.len() { w.m[s] = w.cap(s) }
        let m0 = w.m.clone();
        let mut moved: i128 = 0;
        for _ in 0..2_000 {
            let before = w.m.clone();
            w.step(20);
            moved += w.m.iter().zip(&before).map(|(a, b)| (a - b).abs() as i128).sum::<i128>();
        }
        let heads: Vec<i64> = w.head.clone();
        let spread = heads.iter().max().unwrap() - heads.iter().min().unwrap();
        eprintln!("sealed (pressure {pressure}): {} spans, {} links; {} µg moved in 2000 steps; heads {}..{} µm (spread {spread}); solve {} sweeps max",
            w.spans.len(), w.links.len(), moved, heads.iter().min().unwrap(), heads.iter().max().unwrap(), w.pstats.max_sweeps);
        if pressure {
            assert_eq!(moved, 0);
            assert_eq!(w.m, m0);
            assert_eq!(spread, 0, "one hydrostatic head");
        }
    }

    // Two open tanks at one level joined by a full pipe.
    let mut w = slice(20, 12, |x, k| k >= 1 && (x <= 4 || x >= 15 || k == 1));
    for x in 5..=14 { prime(&mut w, x, 150_000) }
    for x in (0..=4).chain(15..20) { set_level(&mut w, x, 150_000, 600_000) }
    let m0 = w.m.clone();
    for _ in 0..2_000 { w.step(20) }
    let pipe: Vec<i64> = (5..=14).map(|x| w.head[w.span_at(x, 0, 150_000).unwrap()]).collect();
    eprintln!("two tanks at 600 mm joined by a full pipe: {} µg moved in 2000 steps; pipe heads {:?} µm",
        w.m.iter().zip(&m0).map(|(a, b)| (a - b).abs() as i128).sum::<i128>(), pipe);
    assert_eq!(w.m, m0);
    assert!(pipe.iter().all(|&h| h == 600_000), "the pipe's head is the tanks' level");
}

// ---------------------------------------------------------------- Torricelli

/// A tank 30 m long (x 1..=300), floor at 1.0 m, water to 2.05 m; an opening
/// 10 cm high (1.0–1.1 m, centre 1.05 m) through a wall `len` columns thick,
/// pouring into a pit (floor 0.1 m).
fn torricelli(len: usize) -> Layered {
    let nt = 300;
    let open = move |x: usize, k: usize| if x == 0 { false } else if x <= nt { k >= 10 } else if x <= nt + len { k == 10 } else { k >= 1 };
    let mut w = slice(nt + len + 80, 25, open);
    for x in nt + 1..=nt + len { prime(&mut w, x, 1_050_000) }
    for x in 1..=nt { set_level(&mut w, x, 1_050_000, 2_050_000) }
    w
}

#[test]
fn torricelli_outflow_speed() {
    let nt = 300;
    for (len, n, energy, pressure) in [(1, 0, true, true), (1, 0, false, true), (1, 10, true, true), (4, 10, true, true), (4, 10, false, true), (1, 10, false, false), (4, 10, false, false)] {
        let mut w = torricelli(len);
        w.n_milli = n;
        w.energy_contraction = energy;
        w.pressure = pressure;
        let total0 = w.total();
        let out_link = (0..w.links.len()).find(|&l| { let k = w.links[l]; w.spans[k.a].col == nt + len && w.spans[k.b].col == nt + len + 1 }).unwrap();
        let near = w.span_at(nt, 0, 1_050_000).unwrap();
        let near_link = (0..w.links.len()).find(|&l| { let k = w.links[l]; w.spans[k.a].col == nt - 1 && w.spans[k.b].col == nt }).unwrap();
        let in_link = (0..w.links.len()).find(|&l| { let k = w.links[l]; w.spans[k.a].col == nt && w.spans[k.b].col == nt + 1 }).unwrap();
        let mut t = 0;
        let (mut su, mut sq, mut sv, mut sh, mut cnt) = (0.0, 0.0, 0.0, 0.0, 0);
        while t < 8_000 {
            let dt = w.cfl_ms().min(50);
            w.step(dt);
            t += dt;
            if t >= 4_000 {
                // Bernoulli's head at the tank column beside the wall: its level plus the approach velocity head.
                let ua = w.u[near_link] as f64 / 1e6;
                let h = (w.level(near) - 1_050_000) as f64 / 1e6 + ua * ua / (2.0 * G);
                su += w.u[out_link] as f64 / 1e6;
                sq += w.u[in_link] as f64 / 1e6;
                sv += (2.0 * G * h).sqrt();
                sh += h;
                cnt += 1;
            }
        }
        books(&w, total0);
        let (u, q, v, h) = (su / cnt as f64, sq / cnt as f64, sv / cnt as f64, sh / cnt as f64);
        eprintln!("torricelli: opening {len} column(s) long, n {:.3}, energy-head contraction {energy}, pressure {pressure}: entry (discharge/area) {q:.3} m/s, exit link {u:.3} m/s, √(2gh) {v:.3} m/s (h {h:.3} m); ratios {:.3} / {:.3}", n as f64 / 1e3, q / v, u / v);
        if pressure { assert!((u / q - 1.0).abs() < 0.01, "a full opening passes what it takes in") }
        if pressure && energy && n == 0 { assert!((u / v - 1.0).abs() < 0.02) }
        if pressure && !energy && len == 1 { assert!((u / v - 0.5f64.sqrt()).abs() < 0.05, "the known 1/√2 bias") }
    }
}

/// The same tank with a sharp-edged opening: discharge coefficient 0.61
/// (USBR Water Measurement Manual, 3rd ed., 2001: 0.607–0.611) on the link
/// into the opening, a form loss K = 1/Cd² − 1. The opening then passes
/// Cd·√(2gh); a rounded one (the default, 1000) is unchanged.
#[test]
fn torricelli_sharp_edged_opening() {
    let nt = 300;
    for (len, cd) in [(1usize, 610i64), (4, 610), (1, 1_000)] {
        let mut w = torricelli(len);
        w.n_milli = 0;
        let total0 = w.total();
        let out_link = (0..w.links.len()).find(|&l| { let k = w.links[l]; w.spans[k.a].col == nt + len && w.spans[k.b].col == nt + len + 1 }).unwrap();
        let near = w.span_at(nt, 0, 1_050_000).unwrap();
        let near_link = (0..w.links.len()).find(|&l| { let k = w.links[l]; w.spans[k.a].col == nt - 1 && w.spans[k.b].col == nt }).unwrap();
        let in_link = (0..w.links.len()).find(|&l| { let k = w.links[l]; w.spans[k.a].col == nt && w.spans[k.b].col == nt + 1 }).unwrap();
        if cd < 1_000 { w.set_link_cd(in_link, cd) }
        let mut t = 0;
        let (mut su, mut sq, mut sv, mut cnt) = (0.0, 0.0, 0.0, 0);
        while t < 8_000 {
            let dt = w.cfl_ms().min(50);
            w.step(dt);
            t += dt;
            books(&w, total0);
            if t >= 4_000 {
                let ua = w.u[near_link] as f64 / 1e6;
                let h = (w.level(near) - 1_050_000) as f64 / 1e6 + ua * ua / (2.0 * G);
                su += w.u[out_link] as f64 / 1e6;
                sq += w.u[in_link] as f64 / 1e6;
                sv += (2.0 * G * h).sqrt();
                cnt += 1;
            }
        }
        let (u, q, v) = (su / cnt as f64, sq / cnt as f64, sv / cnt as f64);
        eprintln!("torricelli: opening {len} column(s) long, cd {:.3}: entry {q:.3} m/s, exit {u:.3} m/s, √(2gh) {v:.3} m/s; ratios {:.3} / {:.3}", cd as f64 / 1e3, q / v, u / v);
        assert!((u / q - 1.0).abs() < 0.01, "a full opening passes what it takes in");
        let want = cd as f64 / 1e3;
        assert!((u / v - want).abs() < 0.03 * want, "speed/√(2gh) {:.3}, want Cd {want:.3}", u / v);
    }
}

// ---------------------------------------------------------------- trapped air

/// A pond beside a hill with a cave whose only way in is a low tunnel: the
/// cave's air can't get out once the water reaches the tunnel's roof.
#[test]
fn air_trapped_in_a_cave_stops_it_at_the_tunnels_roof() {
    let solid = |x: usize, y: usize, k: usize| {
        if k == 0 { return true }
        if x < 8 { return k <= 1 } // the pond's basin floor
        if k > 20 { return false }
        let cave = (12..18).contains(&x) && (2..8).contains(&y) && (2..6).contains(&k);
        let tunnel = (8..12).contains(&x) && (4..6).contains(&y) && (2..4).contains(&k);
        !(cave || tunnel)
    };
    for pressure in [true, false] {
        let mut w = Layered::from_solid(20, 10, 22, 100, CELL, 0, solid);
        w.pressure = pressure;
        let a = w.area();
        for y in 0..10 { for x in 0..8 { let s = w.span_at(x, y, 2 * CELL).unwrap(); w.m[s] = 800_000 * a } }
        let total0 = w.total();
        let cave: Vec<usize> = (0..w.spans.len()).filter(|&s| { let c = w.spans[s].col; (12..18).contains(&(c % 20)) && w.spans[s].floor == 2 * CELL }).collect();
        w.advance(300_000);
        books(&w, total0);
        let lv = cave.iter().map(|&s| w.level(s)).sum::<i64>() / cave.len() as i64;
        let pond = w.level(w.span_at(3, 5, 2 * CELL).unwrap());
        eprintln!("closed cave (pressure {pressure}): cave level {:.1} mm (tunnel roof 400, cave roof 600), pond {:.1} mm; trapped-air pockets this run {}, air head {:.0} mm",
            mm(lv), mm(pond), w.pstats.trapped, mm(w.head[cave[0]] - w.level(cave[0])));
        if pressure {
            assert!((400_000..=420_000).contains(&lv), "the trapped air holds the cave at the tunnel's roof");
            assert!(pond > 410_000 + 100_000);
        }
    }
}
