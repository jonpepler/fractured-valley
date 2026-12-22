//! `measure <creature>`: the body's proportions standing, new against
//! fv-draw's current ones and the reference measurements, as a table and a
//! side-on silhouette (new in colour over the current one in grey, with the
//! reference heights as lines). Writes figure_lab-measure-<creature>.png.

use fv_figure_lab::pose;
use fv_draw::{quadruped as q, Figure, Hint, Plan};

/// The reference (cm): withers, chest bottom, trunk, head-body length,
/// head length, from research/figure-looks-2026-12-22/proportions.md.
pub fn reference(name: &str) -> Option<[f32; 5]> {
    match name {
        "roe" => Some([70.0, 41.0, 65.0, 115.0, 20.0]),
        "fox" => Some([37.0, 18.5, 43.0, 68.0, 16.5]),
        "hare" => Some([26.0, 14.0, 36.0, 58.0, 11.5]),
        _ => None,
    }
}

/// fv-render's radii for a quadruped (no crouch): the plan's shares with
/// its girth and slimming, as figures.rs computes them.
fn old_radii(f: &Figure) -> Vec<(f32, f32)> {
    let s = &f.shape;
    let (kl, kn, girth) = (s.legs.max(20) as f32 / 100.0, s.neck.max(20) as f32 / 100.0, s.girth.max(20) as f32 / 100.0);
    let crouch = pose::crouch(s);
    let lean = |k: f32| k + (1.0 - k) * crouch;
    let (sb, sn, sl) = (lean(0.88 / kl.sqrt()), lean(0.72 / kn.sqrt()), lean(0.8 / kl.powf(0.7)).max(0.85 * crouch));
    f.plan.bones().iter().enumerate().map(|(i, &(_, _, a, b, _))| {
        let (mut a, mut b) = (a * f.size, b * f.size);
        if i <= 2 { a *= girth; b *= girth }
        if s.bushy_tail && (i == 5 || i == 6) { a *= if i == 5 { 2.4 } else { 3.4 }; b *= if i == 5 { 3.4 } else { 2.6 } }
        let (ka, kb) = match i { 0 | 1 => (sb, sb), 2 => (sn, sn), 3 => (lean(0.8), lean(0.62)), 4 => (lean(0.68), lean(0.55)), 7..=18 => (sl, sl), _ => (1.0, 1.0) };
        (a * ka, b * kb)
    }).collect()
}

/// Withers, chest bottom, trunk (rump to point of shoulder), head-body
/// length (rump to nose), head length, cm.
fn numbers(j: &[[f32; 3]], r: &[(f32, f32)]) -> [f32; 5] {
    let withers = (j[q::SHOULDERS][2] + r[1].1).max(j[q::MID][2] + r[1].0);
    let chest = (j[q::SHOULDERS][2] - r[1].1).min(j[q::MID][2] - r[0].1);
    let rump = j[q::HIPS][0] - r[0].0;
    let trunk = j[q::SHOULDERS][0] + r[1].1 - rump;
    let nose = j[q::SNOUT][0] + r[4].1;
    let head = (j[q::SNOUT][0] - j[q::HEAD][0]).abs() + r[4].0 + r[4].1;
    [withers, chest, trunk, nose - rump, head].map(|v| v * 10.0)
}

/// Distance from p to a round cone (2D, x–z).
fn dist(p: [f32; 2], a: [f32; 2], b: [f32; 2], ra: f32, rb: f32) -> f32 {
    let ba = [b[0] - a[0], b[1] - a[1]];
    let pa = [p[0] - a[0], p[1] - a[1]];
    let l2 = ba[0] * ba[0] + ba[1] * ba[1];
    let t = if l2 > 1e-8 { ((pa[0] * ba[0] + pa[1] * ba[1]) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let d = [pa[0] - ba[0] * t, pa[1] - ba[1] * t];
    (d[0] * d[0] + d[1] * d[1]).sqrt() - (ra + (rb - ra) * t)
}

pub fn run(name: &str, out: &str) {
    let mut rows = Vec::new();
    let mut shapes = Vec::new();
    for old in [true, false] {
        let k = fv_figure_lab::species::kind(name, old);
        assert!(k.plan == Plan::Quadruped, "measure: four-legged creatures only (roe, hare, fox)");
        pose::set_build(k.build);
        // Standing four-square (a walk's stance would bend the legs).
        let j = pose::pose_shaped(k.plan, [0.0, 0.0, 0.0], 0.0, k.size, Hint::Stand, 0.0, &k.shape, &|_, _| 0.0);
        // Length as it travels (a hare sits hunched when still).
        let moving = pose::pose_shaped(k.plan, [0.0, 0.0, 0.0], 0.0, k.size, if name == "hare" { Hint::Hop } else { Hint::Walk }, 0.0, &k.shape, &|_, _| 0.0);
        pose::set_build(None);
        let f = Figure { plan: k.plan, size: k.size, shape: k.shape, joints: j.clone(), ..Figure::default() };
        let r = k.radii.clone().unwrap_or_else(|| old_radii(&f));
        let mut v = numbers(&j, &r);
        v[3] = numbers(&moving, &r)[3];
        rows.push((if old { "now" } else { "new" }, v));
        shapes.push((j, r));
    }
    let refr = reference(name).unwrap();
    println!("{name}: cm        withers  chest-bottom  trunk  head-body(walking)  head");
    for (l, v) in rows.iter().chain([("reference", refr)].iter()) {
        println!("  {l:<10} {:>7.0} {:>13.0} {:>6.0} {:>10.0} {:>5.0}", v[0], v[1], v[2], v[3], v[4]);
    }
    // Side-on silhouettes at 1 px per cm, nose to the right.
    let (w, h) = (220u32, 130u32);
    let (ox, oz) = (90.0f32, 120.0f32);
    let mut img = vec![0u8; (w * h * 4) as usize];
    for p in img.chunks_mut(4) { p.copy_from_slice(&[0xf4, 0xf0, 0xe8, 255]) }
    for (n, (j, r)) in shapes.iter().enumerate() {
        let colour: [u8; 3] = if n == 0 { [0xb8, 0xb4, 0xac] } else { [0x9a, 0x5e, 0x30] };
        for py in 0..h { for px in 0..w {
            let p = [(px as f32 - ox) / 10.0, (oz - py as f32) / 10.0];
            let inside = fv_draw::Plan::Quadruped.bones().iter().enumerate().any(|(i, &(a, b, _, _, _))| dist(p, [j[a][0], j[a][2]], [j[b][0], j[b][2]], r[i].0, r[i].1) <= 0.0);
            if !inside { continue }
            let i = ((py * w + px) * 4) as usize;
            if n == 0 { img[i..i + 3].copy_from_slice(&colour) } else {
                // New over old: solid where it is, the old showing as grey round it.
                img[i..i + 3].copy_from_slice(&colour)
            }
        } }
    }
    // Reference lines: withers and chest bottom (dark), ground.
    for (zc, c) in [(refr[0], [0x20, 0x40, 0xa0]), (refr[1], [0x20, 0x90, 0x40]), (0.0, [0x30, 0x30, 0x30])] {
        let py = (oz - zc) as u32;
        for px in 0..w { if px % 4 < 2 || zc == 0.0 { let i = ((py * w + px) * 4) as usize; img[i..i + 3].copy_from_slice(&c) } }
    }
    let path = format!("{out}/figure_lab-measure-{name}.png");
    // Doubled, for reading.
    let (w2, h2) = (w * 3, h * 3);
    let mut big = vec![0u8; (w2 * h2 * 4) as usize];
    for y in 0..h2 { for x in 0..w2 { let s = (((y / 3) * w + x / 3) * 4) as usize; let d = ((y * w2 + x) * 4) as usize; big[d..d + 4].copy_from_slice(&img[s..s + 4]) } }
    crate::text(&mut big, w2, 6, 6, &format!("{name}: grey = now, brown = new; lines: withers {:.0} cm (blue), chest bottom {:.0} cm (green)", refr[0], refr[1]), 1, [0x20, 0x20, 0x20]);
    for (n, (l, v)) in rows.iter().chain([("ref", refr)].iter()).enumerate() {
        crate::text(&mut big, w2, 6, 20 + 12 * n as u32, &format!("{l:<4} withers {:3.0} chest {:3.0} trunk {:3.0} length {:3.0} head {:3.0}", v[0], v[1], v[2], v[3], v[4]), 1, [0x20, 0x20, 0x20]);
    }
    crate::write_png(&path, w2, h2, &big);
    println!("{path}");
}
