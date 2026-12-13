//! The GPU tick equals the CPU tick bit for bit.
//! VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo test --release --test gpu_equal
use planet::*;

fn gpu(p: &Planet) -> gpu::Gpu {
    let g = gpu::Gpu::new(p).unwrap_or_else(|e| panic!("no GPU: {e} (install mesa-vulkan-drivers and set VK_ICD_FILENAMES)"));
    eprintln!("adapter: {}", g.adapter);
    g
}

fn compare(p: &mut Planet, g: &mut gpu::Gpu, rounds: &[i64]) {
    for (k, &ticks) in rounds.iter().enumerate() {
        for _ in 0..ticks { p.step() }
        g.run(ticks);
        let (s, o) = g.read();
        assert_eq!(s, p.s, "state differs after round {k}");
        assert_eq!(o, p.out, "per-cell results differ after round {k}");
    }
}

/// From a spun-up state (convection, ice, rivers, both interface
/// directions all live), over a day and a bit.
#[test]
fn gpu_matches_cpu() {
    let mut p = Planet::new(Params::new(7));
    for _ in 0..20 * p.tpd() + 1 { p.step() } // an odd tick, so the upload parity is tested too
    let mut g = gpu(&p);
    let tpd = p.tpd();
    compare(&mut p, &mut g, &[1, 7, 300, tpd]);
}

/// A state pushed to the branches normal weather doesn't reach: winds
/// fast enough to hit the mass-flux limiter, dry soil (the evaporation
/// clamp), and temperatures off both ends of the saturation table.
#[test]
fn gpu_matches_cpu_under_stress() {
    let mut p = Planet::new(Params::new(7));
    for _ in 0..5 * p.tpd() { p.step() }
    let n = p.f.n;
    for c in 0..n * n {
        if c % 7 == 0 { p.s.u1[c] *= 6; p.s.v2[c] = 150_000_000 * if c % 2 == 0 { 1 } else { -1 } }
        if p.f.land[c] && c % 3 == 0 { p.s.soil[c] = c as i64 % 5 }
    }
    // a very cold and a very hot column
    p.s.hs[100] = if p.f.land[100] { C_LAND } else { C_SEA } * 170;
    p.s.hs[200] = if p.f.land[200] { C_LAND } else { C_SEA } * 360;
    let mut g = gpu(&p);
    compare(&mut p, &mut g, &[1, 2, 5]);
}

/// The 26.2 km level (a 16-partition world, 64 × 64 cells of 26.2 km),
/// refined from 105 km, over a day and a bit.
#[test]
fn gpu_matches_cpu_at_26_km() {
    let mut c = Planet::new(Params::sized(7, 16));
    for _ in 0..20 * c.tpd() { c.step() }
    let mut p = c.refine(4, 40);
    for _ in 0..2 * p.tpd() + 1 { p.step() }
    let mut g = gpu(&p);
    let tpd = p.tpd();
    compare(&mut p, &mut g, &[1, 7, 300, tpd]);
}
