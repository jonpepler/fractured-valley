//! The exposure's sample of far land (fv-render `far_sample`, WO28): about
//! 4 096 far cells, chosen by where they are, stand for all of the 50 m
//! valley's (868 000 at 10 cm): the exposure's key (the lit surfaces' 75th
//! percentile) and the tops' median from the sample are within 2 % of
//! those from every far cell, at noon, with the sun 4° up and under the
//! moon.

use fv_core::rad::Sky;
use fv_draw::far_light::Shares;
use fv_render::far_sample::{percentile_mixed, Entry, FarSample};
use fv_wasm::valley::{self, far_faces, quiet_light, Drawn, DETAIL_10CM, OPEN_PZ};
use std::collections::HashMap;

fn sky_at(deg: f64, moon_uw: i64) -> Sky {
    let (u, h) = (deg.to_radians().sin(), deg.to_radians().cos());
    let q = |v: f64| (v * 65536.0) as i64;
    Sky {
        sun_w_m2: if u > 0.0 { (1000.0 * u.powf(0.6)) as i64 } else { 0 },
        sun_dir: [q(0.6 * h), q(0.8 * h), q(-u)],
        sky_w_m2: if u > 0.0 { (60.0 * u.sqrt()) as i64 } else { 0 },
        moon_uw_m2: moon_uw,
        moon_dir: [q(0.45), q(-0.35), q(-0.82)],
        ..Sky::NIGHT
    }
}

fn percentile(v: &mut [f32], q: f32) -> f32 { v.sort_unstable_by(|a, b| a.total_cmp(b)); v[((v.len() - 1) as f32 * q) as usize] }

#[test]
fn a_fixed_sample_of_far_land_sets_the_exposure_as_all_of_it_would() {
    // (As fv-render counts surfaces lit.)
    const LIT_MIN: f32 = 0.00003;
    let (mut sim, mut v) = valley::build(50, 7);
    v.set_detail(DETAIL_10CM);
    let mut held: HashMap<u32, Vec<Drawn>> = HashMap::new();
    for (what, sky) in [("noon", sky_at(60.0, 0)), ("sun 4°", sky_at(4.0, 0)), ("moon", sky_at(-20.0, 2_400))] {
        sim.sky = sky;
        let t0 = std::time::Instant::now();
        loop {
            v.fill(&sim, 1e9);
            if let Some(p) = v.view(&sim).1 {
                if p.reset { held.clear() }
                for (b, _, ds) in p.bricks { if ds.is_empty() { held.remove(&b); } else { held.insert(b, ds); } }
            }
            if v.unsummarised() + v.shadows_left() == 0 { break }
        }
        let light = quiet_light(&sky);
        let mut sample = FarSample::default();
        let (mut lit, mut top) = (Vec::new(), Vec::new());
        for (b, ds) in &held {
            let mut es = Vec::with_capacity(ds.len());
            for d in ds {
                let s = Shares { sun: d.sun, was: d.was, older: d.older, odd: false, sky: d.sky, moon: d.moon, faces: far_faces(d.faces), key: b * 512 + d.l as u32 };
                let l: f32 = light.lit_q(&s).iter().sum();
                if l > LIT_MIN { lit.push(l) }
                if d.faces & OPEN_PZ != 0 { top.push(l) }
                es.push(Entry::new(s, d.faces & OPEN_PZ != 0));
            }
            sample.set(*b, es);
        }
        let n = sample.len();
        let s = sample.lights(&light, LIT_MIN);
        let (key_all, mid_all) = (percentile(&mut lit, 0.75), percentile(&mut top, 0.5));
        let (key, mid) = (percentile_mixed(&[], &[], &s.lit, s.weight, 0.75), percentile_mixed(&[], &[], &s.top, s.weight, 0.5));
        eprintln!("{what}: drawn in {:.1} s; {n} far cells, sample {} lit ({} tops), each for {}: key {key:.5} vs {key_all:.5} W/m², tops' middle {mid:.5} vs {mid_all:.5}", t0.elapsed().as_secs_f64(), s.lit.len(), s.top.len(), s.weight);
        assert!(n > 500_000, "{what}: {n} far cells");
        assert!(s.lit.len() <= fv_render::far_sample::WANT, "{what}: sample of {}", s.lit.len());
        assert!((key / key_all - 1.0).abs() <= 0.02, "{what}: key {key} vs {key_all}");
        assert!((mid / mid_all - 1.0).abs() <= 0.02, "{what}: tops' middle {mid} vs {mid_all}");
    }
}
