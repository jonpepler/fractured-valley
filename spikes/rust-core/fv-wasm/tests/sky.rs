//! The generated valley's far ground follows the sky (WO28): at every view
//! through a sunset, a sunrise and a whole 20-minute day (the fastest clock
//! expected), the 40 cm blocks' light is what the same blocks lit afresh
//! under that view's sky would get (the same slope and shade): the median
//! block within 10 %, down to full night. The blocks come as shares, lit
//! as the screen lights them (the sky now times the shares held).
//!
//! The view's budget is counted in bricks, not milliseconds, so the test is
//! the same on any machine: each view redraws as many bricks as makes a
//! sweep of this valley's shadows take as many views as one of the 50 m
//! valley's at 40 cm does in the browser. Natively that sweep takes 127 ms
//! (example `redraw_cost`); at half that speed in the browser, within a
//! view's 12 ms, about 21 views: 30 here, to spare.

use fv_core::rad::Sky;
use fv_wasm::valley::{self, drawn_light, far_faces, quiet_light, share_of, Drawn, DETAIL_40CM, OPEN_PZ};
use std::collections::HashMap;

/// The least light the screen tells from none, summed over the bands.
const FLOOR: f32 = 3.0 / 1024.0;

/// Views a sweep of the shadows takes (see the module notes).
const SWEEP_VIEWS: usize = 30;

/// The sun's direction toward it (x east, y north, z up) at `hour` at
/// latitude 52° N with the sun 15° north of the equator (May).
fn to_sun(hour: f64) -> [f64; 3] {
    let (lat, dec) = (52f64.to_radians(), 15f64.to_radians());
    let h = ((hour - 12.0) * 15.0).to_radians();
    [-dec.cos() * h.sin(), lat.cos() * dec.sin() - lat.sin() * dec.cos() * h.cos(), lat.sin() * dec.sin() + lat.cos() * dec.cos() * h.cos()]
}

/// The sky at `hour` (as fv-showcase's clear sky: the sun's beam and the
/// sky's light from its height, twilight after sunset, through the moon's
/// channel below 1 W/m²).
fn sky_at(hour: f64) -> Sky {
    let d = to_sun(hour);
    let up = d[2];
    if up <= 0.02 {
        let depth = -up.asin().to_degrees();
        let tw = 3.0 * 10f64.powf(-depth / 3.0);
        // (The sun's direction is kept under the horizon: the valley traces
        // the morning's shadows toward it before it rises.)
        let mut s = Sky { sun_dir: d.map(|v| (-v * 65_536.0) as i64), ..Sky::NIGHT };
        if tw >= 1.0 { s.sky_w_m2 = tw.round() as i64 } else if tw * 1e6 >= 1.0 { s.moon_uw_m2 = (tw * 1e6) as i64 }
        return s;
    }
    Sky { sun_w_m2: (1000.0 * up.powf(0.6)) as i64, sun_dir: d.map(|v| (-v * 65_536.0) as i64), sky_w_m2: (60.0 * up.sqrt()) as i64, ..Sky::NIGHT }
}

fn elevation(hour: f64) -> f64 { to_sun(hour)[2].asin().to_degrees() }

fn median(mut v: Vec<f32>) -> f32 { v.sort_by(|a, b| a.total_cmp(b)); if v.is_empty() { 0.0 } else { v[v.len() / 2] } }

/// Run the valley from `from` to `to` (hours, `to` may pass midnight) on a
/// day `day_min` minutes long (one view per 50 ms tick), checking every
/// view. Returns the worst view's median error.
fn run(name: &str, from: f64, to: f64, day_min: f64) -> f32 {
    let (mut sim, mut v) = valley::build(20, 7);
    v.set_detail(DETAIL_40CM);
    v.budget_ms = 0.0;
    sim.sky = sky_at(from);
    while v.unsummarised() > 0 { v.fill(&sim, 1e9) }
    // The screen's copy, from the patches.
    let mut held: HashMap<u32, Vec<Drawn>> = HashMap::new();
    let take = |p: Option<valley::Patch>, held: &mut HashMap<u32, Vec<Drawn>>| -> usize {
        let Some(p) = p else { return 0 };
        if p.reset { held.clear() }
        let n = p.bricks.len();
        for (b, _, ds) in p.bricks { if ds.is_empty() { held.remove(&b); } else { held.insert(b, ds); } }
        n
    };
    take(v.view(&sim).1, &mut held);
    let bricks = held.len();
    let per_view = bricks.div_ceil(SWEEP_VIEWS).max(1);
    let views = (((to - from) / 24.0) * day_min * 60.0 * 20.0).round() as usize;
    let dh = (to - from) / views as f64;
    // Each block's shares lit afresh (traced toward the sun now), made
    // again whenever the sun has moved 0.25° (while it's up).
    let mut fresh: HashMap<(u32, u16), (u16, u8, u8, u8)> = HashMap::new();
    let mut fresh_dir = [0.0f64; 3];
    let (mut worst, mut worst_at, mut resent_all, mut sent_total, mut sent_most) = (0.0f32, String::new(), 0, 0usize, 0usize);
    let mut rows = Vec::new();
    for i in 1..=views {
        let hour = from + dh * i as f64;
        sim.sky = sky_at(hour);
        let (_, p) = v.view(&sim);
        let sent = take(p, &mut held);
        if sent * 2 > bricks { resent_all += 1 }
        sent_total += sent;
        sent_most = sent_most.max(sent);
        for _ in 1..per_view { v.fill(&sim, 0.0) }
        let d = to_sun(hour);
        if fresh.is_empty() || (d[2] > 0.0 && d.iter().zip(&fresh_dir).map(|(a, b)| a * b).sum::<f64>() < 0.25f64.to_radians().cos()) {
            fresh = v.reference(&sim).into_iter().map(|(b, _, x)| ((b, x.l), (x.faces, x.sun, x.sky, x.moon))).collect();
            fresh_dir = d;
        }
        let light = quiet_light(&sim.sky);
        let (mut h, mut f, mut err) = (Vec::new(), Vec::new(), Vec::new());
        for (b, ds) in &held {
            for x in ds {
                if x.faces & OPEN_PZ == 0 { continue }
                let Some(&(faces, sun, sky, moon)) = fresh.get(&(*b, x.l)) else { continue };
                let now: f32 = drawn_light(&light, x).iter().sum();
                let want: f32 = light.lit(far_faces(faces), share_of(sun), share_of(sky), share_of(moon)).iter().sum();
                h.push(now);
                f.push(want);
                // Within the screen's floor (a 1/1024 W/m² step in each of
                // the three bands; less is none) is as close as it can be.
                err.push(if (now - want).abs() <= FLOOR { 0.0 } else { (now - want).abs() / want.max(FLOOR) });
            }
        }
        let (mh, mf, me) = (median(h), median(f), median(err));
        // (Each block against itself: the median of all blocks' light can
        // jump between the lit and the shaded ones, and isn't asserted.)
        let off = me;
        if off > worst { worst = off; worst_at = format!("view {i}, {hour:.3} h, sun {:.2}°", elevation(hour)) }
        if i % (views / 12).max(1) == 0 || i == views {
            rows.push(format!("{name}: view {i:6} {hour:6.2} h sun {:6.2}° held median {mh:9.4} W/m², fresh {mf:9.4}, median block off {:5.1} %", elevation(hour), me * 100.0));
        }
    }
    for r in &rows { eprintln!("{r}") }
    eprintln!("{name}: {views} views, {bricks} bricks, {per_view} redrawn a view; bricks sent again {sent_total} in all, at most {sent_most} in a view, over half of them {resent_all} times; worst view {:.1} % at {worst_at}", worst * 100.0);
    assert!(worst <= 0.10, "{name}: the median far block is {:.1} % off at {worst_at}", worst * 100.0);
    worst
}

#[test]
fn far_ground_follows_the_sky_down_to_full_night() {
    // From the sun 12° up to 9° below, on a 1-hour day (24 times real time).
    run("sunset", 17.9, 20.6, 60.0);
}

#[test]
fn far_ground_follows_the_sky_at_sunrise() {
    run("sunrise", 3.4, 6.1, 60.0);
}

#[test]
fn far_ground_follows_the_sky_through_a_20_minute_day() {
    run("20-minute day", 0.0, 24.0, 20.0);
}

#[test]
fn the_far_lights_copies_of_the_engines_numbers_match() {
    // fv-draw needs no fv-core, so it holds copies: they must agree.
    let b = fv_core::tables::tables().bands[5_778].map(|f| f as f64 / (1u64 << 32) as f64);
    assert_eq!(b, fv_draw::far_light::BANDS_5778);
    assert_eq!(fv_core::rad::MOON_REFLECTANCE.map(|r| r as f64), fv_draw::far_light::MOON_REFLECTANCE);
}

/// Known gap (fv-soak/known-gaps/wo28-renderer.tsv): far land is lit only
/// by the sun, sky and moon. Beside a fire at night, the quiet cells just
/// past the refined ones get none of its light, while the refined ones at
/// the same distance from it do: the ground goes dark at the edge of the
/// simulation's window (and a far log's own glow isn't drawn at all).
#[test]
#[should_panic(expected = "isn't lit by the fire")]
fn far_ground_beside_a_fire_is_lit_by_it() {
    let (near, quiet, refined) = valley::fire_edge_check(20, 45);
    eprintln!("beside a fire at night, from {near:.0} cells off: quiet tops' mean {quiet:.5} W/m², refined tops' {refined:.5}");
    assert!(refined > 0.0);
    assert!(quiet >= 0.5 * refined, "far ground beside a fire isn't lit by the fire: {quiet:.4} W/m² against the simulation's {refined:.4} at the same distance");
}

/// No brick's shadows are left behind for good, at any pace: a sweep isn't
/// begun again until every brick in it is traced (nearest the focus first,
/// but all of them), so through a sunset every drawn brick's shadows are
/// at most two sweeps old, and at most as far behind the sun as it moves
/// (from 40° up to 3° below)
/// in a sweep, plus the 1° a sweep waits for.
///
/// Paces as the sandbox runs a 20-minute day (fv-sandbox web,
/// sandbox-worker.ts): at 4× a view each 50 ms; at 16× and 64× ("fast")
/// a view each batch, at least 33 ms of running and the 30 ms fill.
/// Views a sweep takes: as the 50 m valley's at 10 cm natively with 30 ms
/// fills (85, example `sky_cost`), and at 40 cm (2).
#[test]
fn shadows_keep_up_within_a_sweep_at_every_pace() {
    let deg_per_s = 360.0 / (20.0 * 60.0);
    for (pace, speed, view_s) in [("4×", 4.0, 0.05), ("16×", 16.0, 0.063), ("64×", 64.0, 0.063)] {
        for (scale, sweep_views) in [("10 cm", 85usize), ("40 cm", 2)] {
            let step = speed * view_s * deg_per_s;
            let (mut sim, mut v) = valley::build(20, 7);
            v.set_detail(DETAIL_40CM);
            v.budget_ms = 0.0;
            let mut e = 40.0f64;
            let sky = |e: f64| { let (u, h) = (e.to_radians().sin(), e.to_radians().cos()); Sky { sun_w_m2: (1000.0 * u.max(0.0).powf(0.6)) as i64, sun_dir: [-0.6 * h, -0.8 * h, -u].map(|x| (x * 65_536.0) as i64), sky_w_m2: (60.0 * u.max(0.0).sqrt()) as i64, ..Sky::NIGHT } };
            sim.sky = sky(e);
            while v.unsummarised() + v.shadows_left() > 0 { v.fill(&sim, 1e9) }
            let bricks = v.current().iter().map(|d| d.0).collect::<std::collections::BTreeSet<_>>().len();
            let per_view = bricks.div_ceil(sweep_views).max(1);
            let (mut worst_deg, mut worst_age) = (0.0f32, 0u32);
            while e > -3.0 {
                e -= step;
                sim.sky = sky(e);
                for _ in 0..per_view { v.fill(&sim, 0.0) }
                let _ = v.view(&sim);
                let (d, a) = v.shadow_lag();
                worst_deg = worst_deg.max(d);
                worst_age = worst_age.max(a);
            }
            let bound = 1.0 + (sweep_views + 1) as f32 * step as f32 + 0.5;
            eprintln!("{pace} ({step:.2}° a view), {scale} ({sweep_views} views a sweep): shadows at worst {worst_deg:.1}° behind the sun, {worst_age} sweeps old (bound {bound:.1}°)");
            assert!(worst_age <= 2, "{pace} {scale}: a brick's shadows are {worst_age} sweeps old");
            assert!(worst_deg <= bound, "{pace} {scale}: shadows {worst_deg:.1}° behind, over {bound:.1}°");
        }
    }
}
