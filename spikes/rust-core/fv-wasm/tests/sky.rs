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

/// How close counts as the same, summed over the bands (the screen's
/// floor once: 1/1024 W/m² a band; the screen now keeps far less).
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
/// sky's light from its height, the measured twilight after sunset).
fn sky_at(hour: f64) -> Sky {
    let d = to_sun(hour);
    let up = d[2];
    if up <= fv_core::twilight::TOP_UP {
        // The measured twilight (fv-core `twilight`). (The sun's direction
        // is kept under the horizon: the valley traces the morning's
        // shadows toward it before it rises.)
        return fv_core::twilight::clear_sky(up.asin().to_degrees(), d.map(|v| (-v * 65_536.0) as i64));
    }
    Sky { sun_w_m2: (1000.0 * up.powf(0.6)) as i64, sun_dir: d.map(|v| (-v * 65_536.0) as i64), sky_w_m2: (60.0 * up.sqrt()) as i64, ..Sky::NIGHT }
}

fn elevation(hour: f64) -> f64 { to_sun(hour)[2].asin().to_degrees() }

fn median(mut v: Vec<f32>) -> f32 { v.sort_by(|a, b| a.total_cmp(b)); if v.is_empty() { 0.0 } else { v[v.len() / 2] } }

/// Run the valley from `from` to `to` (hours, `to` may pass midnight) on a
/// day `day_min` minutes long (one view per 50 ms tick), checking every
/// view. Returns the worst view's median error.
fn run(name: &str, from: f64, to: f64, day_min: f64) -> f32 { run_as(name, from, to, day_min, Drawing::Latest) }

/// What [`run_as`] checks of each far block's sun share: its latest trace,
/// or the share the screen draws (fading from one sweep's shadows to the
/// next, [`valley::Valley::far_blend`]), in the game or as a film draws it
/// ([`valley::Valley::set_film`]: every sweep done before each view).
#[derive(Clone, Copy, PartialEq)]
enum Drawing { Latest, Game, Film }

fn run_as(name: &str, from: f64, to: f64, day_min: f64, how: Drawing) -> f32 {
    let (mut sim, mut v) = valley::build(20, 7);
    v.set_detail(DETAIL_40CM);
    v.budget_ms = 0.0;
    v.set_film(how == Drawing::Film);
    sim.sky = sky_at(from);
    while v.unsummarised() > 0 { v.fill(&sim, 1e9) }
    // The screen's copy, from the patches.
    let mut held = Held::new();
    let take = |p: Option<valley::Patch>, held: &mut Held| -> usize {
        let Some(p) = p else { return 0 };
        let n = p.bricks.len();
        hold(Some(p), held);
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
        let blend = if how == Drawing::Latest { [0.0; 2] } else { v.far_blend() };
        let (mut h, mut f, mut err) = (Vec::new(), Vec::new(), Vec::new());
        for (b, (odd, ds)) in &held {
            for x in ds {
                if x.faces & OPEN_PZ == 0 { continue }
                let Some(&(faces, sun, sky, moon)) = fresh.get(&(*b, x.l)) else { continue };
                let drawn = fv_draw::far_light::Shares { sun: x.sun, was: x.was, older: x.older, odd: *odd, ..Default::default() }.sun_drawn(blend);
                let now: f32 = if how == Drawing::Latest { drawn_light(&light, x).iter().sum() } else { light.lit(far_faces(x.faces), drawn, share_of(x.sky), share_of(x.moon)).iter().sum() };
                let want: f32 = light.lit(far_faces(faces), share_of(sun), share_of(sky), share_of(moon)).iter().sum();
                h.push(now);
                f.push(want);
                // Within 1/1024 W/m² in each of the three bands is as
                // close as matters.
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

/// As drawn in a film (every sweep done before each frame): the far land
/// the screen shows keeps within the same 10 % of a fresh trace through
/// the sunset, so it agrees with the refined land beside it.
#[test]
fn a_film_draws_the_far_ground_as_the_sky_is_down_to_full_night() {
    run_as("sunset, a film", 17.9, 20.6, 60.0, Drawing::Film);
}

/// Known gap (wo28, 2027-01-05): in the game the screen fades each sweep's
/// shadows in over the next (so no front crosses the land), and what it
/// shows trails the latest traces by about a sweep and a half: through a
/// dusk at 16×, its sun shares are further off a fresh trace than the
/// traces themselves (by about half again or more). Wanted: no further.
#[test]
#[should_panic(expected = "trails the traces")]
fn the_far_shadows_drawn_in_the_game_keep_up_with_the_traces() {
    let (mut sim, mut v, mut held, bricks) = settled_valley(20.0);
    // 16×, a view each 63 ms; ten views a sweep.
    let step = 16.0 * 0.063 * 360.0 / (20.0 * 60.0);
    let per_view = bricks.div_ceil(10).max(1);
    let (mut e, mut views, mut fresh_at) = (20.0f64, 0usize, f64::MAX);
    let mut fresh: HashMap<(u32, u16), u8> = HashMap::new();
    let (mut drawn_off, mut latest_off) = (0.0f64, 0.0f64);
    while e > 2.0 {
        e -= step;
        sim.sky = sun_at(e);
        sim.world.tick += 1;
        for _ in 0..per_view { v.fill(&sim, 0.0) }
        hold(v.view(&sim).1, &mut held);
        views += 1;
        if views < 40 { continue }
        if (fresh_at - e).abs() >= 0.25 { fresh = v.reference(&sim).into_iter().map(|(b, _, d)| ((b, d.l), d.sun)).collect(); fresh_at = e }
        let drawn = drawn_suns(&held, v.far_blend());
        for (b, (_, ds)) in &held {
            for d in ds {
                let Some(&f) = fresh.get(&(*b, d.l)) else { continue };
                drawn_off += (drawn[&(*b, d.l)] - share_of(f)).abs() as f64;
                latest_off += (share_of(d.sun) - share_of(f)).abs() as f64;
            }
        }
    }
    eprintln!("{views} views: drawn sun shares off a fresh trace {drawn_off:.1} in all, the latest traces {latest_off:.1}");
    assert!(drawn_off <= 1.1 * latest_off, "the drawing trails the traces: off a fresh trace {drawn_off:.1} against {latest_off:.1}");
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
/// in a sweep, plus the 1° a sweep waits for (aimed half a sweep ahead,
/// about half that).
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
            let (mut worst_deg, mut worst_age, mut steady, mut views) = (0.0f32, 0u32, 0.0f32, 0usize);
            while e > -3.0 {
                e -= step;
                sim.sky = sky(e);
                // (A tick a view: the valley aims its traces ahead by the
                // sky's rate per tick.)
                sim.world.tick += 1;
                for _ in 0..per_view { v.fill(&sim, 0.0) }
                let _ = v.view(&sim);
                let (d, a) = v.shadow_lag();
                // (And after two sweeps, the rate the traces aim by learnt.)
                views += 1;
                if views > 2 * sweep_views + 2 { steady = steady.max(d) }
                worst_deg = worst_deg.max(d);
                worst_age = worst_age.max(a);
            }
            let bound = 1.0 + (sweep_views + 1) as f32 * step as f32 + 0.5;
            eprintln!("{pace} ({step:.2}° a view), {scale} ({sweep_views} views a sweep): shadows at worst {worst_deg:.1}° off the sun, {worst_age} sweeps old (bound {bound:.1}°); once the sun's pace is learnt, {}", if views > 2 * sweep_views + 2 { format!("{steady:.1}°") } else { "not in this run".into() });
            assert!(worst_age <= 2, "{pace} {scale}: a brick's shadows are {worst_age} sweeps old");
            assert!(worst_deg <= bound, "{pace} {scale}: shadows {worst_deg:.1}° behind, over {bound:.1}°");
        }
    }
}

/// Known gap (WO28, 25 Dec 2026): on a machine a fifth this one's speed, at
/// 1× (a 20-minute day), a sweep of the 10 cm far land's shadows takes
/// about 1,100 views (55 s): the shadows trail the sun by up to about
/// a sweep's worth less half (aimed ahead), several degrees at dusk.
/// Wanted: within 2°. The cure proposed: a fast first pass at 40 cm when
/// the lag passes about 5° (two views a sweep here), refined at 10 cm
/// after.
#[test]
#[should_panic(expected = "behind the sun on a slow machine")]
fn far_shadows_keep_within_two_degrees_on_a_slow_machine() {
    let deg_per_s = 360.0 / (20.0 * 60.0);
    let step = 0.05 * deg_per_s;
    // The 50 m valley's 10 cm sweep in the browser at a fifth this
    // machine's speed: about 1,100 views (WO28 browser timings).
    let sweep_views = 1100;
    let (mut sim, mut v) = valley::build(20, 7);
    v.set_detail(DETAIL_40CM);
    v.budget_ms = 0.0;
    let mut e = 50.0f64;
    let sky = |e: f64| { let (u, h) = (e.to_radians().sin(), e.to_radians().cos()); Sky { sun_w_m2: (1000.0 * u.max(0.0).powf(0.6)) as i64, sun_dir: [-0.6 * h, -0.8 * h, -u].map(|x| (x * 65_536.0) as i64), sky_w_m2: (60.0 * u.max(0.0).sqrt()) as i64, ..Sky::NIGHT } };
    sim.sky = sky(e);
    while v.unsummarised() + v.shadows_left() > 0 { v.fill(&sim, 1e9) }
    let bricks = v.current().iter().map(|d| d.0).collect::<std::collections::BTreeSet<_>>().len();
    let (mut worst, mut views, mut credit) = (0.0f32, 0usize, 0.0f64);
    while e > 0.0 {
        e -= step;
        sim.sky = sky(e);
        sim.world.tick += 1;
        // (As many bricks a view as a fifth the speed allows.)
        credit += bricks as f64 / sweep_views as f64;
        while credit >= 1.0 { v.fill(&sim, 0.0); credit -= 1.0 }
        let _ = v.view(&sim);
        views += 1;
        if views > sweep_views { worst = worst.max(v.shadow_lag().0) }
    }
    eprintln!("1× at a fifth the speed, 10 cm ({sweep_views} views a sweep): shadows at worst {worst:.1}° off the sun at dusk");
    assert!(worst <= 2.0, "shadows {worst:.1}° behind the sun on a slow machine");
}

/// With the sun 9° under the horizon the twilight left is about 3 mW/m²,
/// and the simulation's light packets are whole µJ, so refined ground gets
/// none of it; the picture draws it by its shares, as the far land beside
/// it ([`valley::Valley::near_weight`]), and it isn't black.
#[test]
fn refined_ground_is_lit_in_deep_twilight() {
    use fv_core::sim::{Command, Fill, Scheduled};
    let (mut sim, mut v) = valley::build(20, 7);
    let (cx, cy) = (sim.world.nx / 2, sim.world.ny / 2);
    let top = |sim: &fv_core::sim::Sim, v: &valley::Valley, x: usize, y: usize| (0..sim.world.nz).rev().find(|&z| v.quiet_light(sim, x as i64, y as i64, z as i64).is_some()).unwrap();
    let z = top(&sim, &v, cx, cy) + 3;
    sim.schedule(Scheduled { tick: sim.world.tick, peer: 0, seq: 0, command: Command::Put { x: cx as u16, y: cy as u16, z: z as u16, fill: Fill::Air, t: fv_core::units::celsius(10) } });
    sim.step();
    // The sun 9° down: 3 mW/m² of twilight, through the moon's channel.
    sim.sky = Sky { moon_uw_m2: 3000, ..Sky::NIGHT };
    for _ in 0..8 { sim.step() }
    let (view, _) = v.view(&sim);
    let (mut lit, mut n) = (0.0f32, 0);
    for z in 0..view.nz - 1 { for y in 0..view.ny { for x in 0..view.nx {
        let c = &view.cells[(z * view.ny + y) * view.nx + x];
        if c.kind == fv_core::view::AIR || view.cells[((z + 1) * view.ny + y) * view.nx + x].kind != fv_core::view::AIR { continue }
        lit += c.light.iter().sum::<f32>();
        n += 1;
    }}}
    eprintln!("{n} refined open tops under 3 mW/m² of twilight: mean {:.6} W/m²", lit / n.max(1) as f32);
    assert!(n > 0 && lit > 0.0, "refined ground is black in deep twilight");
}

/// Far grass lit from its shares against the same grass refined and lit by
/// the simulation (as the example `seam_sky`: a patch of the generated
/// valley refined, the sky set, the simulation run till its light is all
/// under it, the mean over the patch's open tops away from its edges): far
/// ÷ refined for a clear sky with the sun every 2° from 2° to 60°, an
/// overcast noon, and half cloud with the sun 45° and 20° up. Measured
/// once for the tests below.
fn seam_rows() -> &'static Vec<(String, f64)> {
    static ROWS: std::sync::OnceLock<Vec<(String, f64)>> = std::sync::OnceLock::new();
    ROWS.get_or_init(|| {
        use fv_core::sim::{Command, Fill, Scheduled};
        let clear = |e: f64| { let (u, h) = (e.to_radians().sin(), e.to_radians().cos()); Sky { sun_w_m2: (1000.0 * u.powf(0.6)) as i64, sun_dir: [0.6 * h, 0.8 * h, -u].map(|v| (v * 65_536.0) as i64), sky_w_m2: (60.0 * u.sqrt()) as i64, ..Sky::NIGHT } };
        let half = |e: f64, sun: i64, sky: i64| Sky { sun_w_m2: sun, sky_w_m2: sky, clear: false, ..clear(e) };
        let mut cases: Vec<(String, Sky)> = (1..=30).map(|k| (format!("clear {}°", 2 * k), clear(2.0 * k as f64))).collect();
        cases.push(("overcast".into(), Sky { sky_w_m2: 150, clear: false, ..Sky::NIGHT }));
        cases.push(("half cloud 45°".into(), half(45.0, 450, 100)));
        cases.push(("half cloud 20°".into(), half(20.0, 250, 70)));
        cases.into_iter().map(|(name, sky)| {
            let (mut sim, mut v) = valley::build(40, 7);
            let (cx, cy) = (sim.world.nx / 2, sim.world.ny / 2);
            for d in 0..25u32 {
                let (x, y) = (cx - 16 + d as usize % 5 * 8, cy - 16 + d as usize / 5 * 8);
                let z = (0..sim.world.nz).rev().find(|&z| v.quiet_light(&sim, x as i64, y as i64, z as i64).is_some()).unwrap() + 3;
                sim.schedule(Scheduled { tick: sim.world.tick, peer: 0, seq: d, command: Command::Put { x: x as u16, y: y as u16, z: z as u16, fill: Fill::Air, t: fv_core::units::celsius(10) } });
            }
            sim.step();
            sim.sky = sky;
            for _ in 0..8 { sim.step() }
            let (view, _) = v.view(&sim);
            let (mut s, mut q, mut k) = (0.0f64, 0.0f64, 0);
            let m = 12;
            for z in 0..view.nz - 1 { for y in m..view.ny.saturating_sub(m) { for x in m..view.nx.saturating_sub(m) {
                let c = &view.cells[(z * view.ny + y) * view.nx + x];
                if c.kind == fv_core::view::AIR || view.cells[((z + 1) * view.ny + y) * view.nx + x].kind != fv_core::view::AIR { continue }
                let Some(l) = v.quiet_light(&sim, view.at[0] as i64 + x as i64, view.at[1] as i64 + y as i64, view.at[2] as i64 + z as i64) else { continue };
                s += c.light.iter().sum::<f32>() as f64; q += l.iter().sum::<f32>() as f64; k += 1;
            }}}
            assert!(k > 100, "{name}: only {k} tops");
            let r = q / s.max(1e-12);
            eprintln!("{name}: {k} refined open tops, simulation {:.3} W/m², far {:.3} W/m², ×{r:.3}", s / k.max(1) as f64, q / k.max(1) as f64);
            (name, r)
        }).collect()
    })
}

/// Far grass is as bright as refined grass under an overcast noon (the
/// commonest British sky), within 1 %, and never far off on average over
/// the skies of [`seam_rows`]. The 3 % there is no new limit: it only stops
/// things getting worse while the real one, 2 %, is a known gap (the next test).
#[test]
fn far_grass_is_as_bright_as_refined_grass() {
    let rows = seam_rows();
    let overcast = rows.iter().find(|r| r.0 == "overcast").unwrap().1;
    let mean = off_on_average(rows);
    eprintln!("far grass off refined grass: overcast {:.2} %, {:.1} % on average over {} skies", (overcast - 1.0).abs() * 100.0, mean * 100.0, rows.len());
    assert!((overcast - 1.0).abs() <= 0.01, "far grass {:.1} % off refined grass under an overcast sky", (overcast - 1.0).abs() * 100.0);
    assert!(mean <= 0.03, "far grass {:.1} % off refined grass on average", mean * 100.0);
}

fn off_on_average(rows: &[(String, f64)]) -> f64 { rows.iter().map(|r| (r.1 - 1.0).abs()).sum::<f64>() / rows.len() as f64 }

/// Known gap (WO25, 27 Dec 2026; the engine's, the same as the next one's):
/// far grass is 2.6 % off refined grass on average, wanted 2 %. Blades with
/// their real surface make the simulation's sunlight on them jitter more
/// between sun heights 2° apart (up to about 7 %, 4 % before), and no smooth
/// curve does better (`far_light_fit` tries them all).
#[test]
#[should_panic(expected = "off refined grass on average")]
fn far_grass_is_as_bright_as_refined_grass_on_average() {
    let mean = off_on_average(seam_rows());
    assert!(mean <= 0.02, "far grass {:.1} % off refined grass on average", mean * 100.0);
}

/// Known gap (WO28, 2026-12-25; the engine's): at single sun heights far
/// grass is more than 5 % off refined grass, because the simulation's
/// sunlight on grass jitters by up to about ±5 % between sun heights 2°
/// apart (its sunbeams step down the columns), which the far land's smooth
/// fit doesn't follow. Wanted: within 5 % at every sky of [`seam_rows`].
#[test]
#[should_panic(expected = "off refined grass at a single sky")]
fn far_grass_is_within_five_percent_of_refined_grass_at_every_sky() {
    let rows = seam_rows();
    let worst = rows.iter().max_by(|a, b| (a.1 - 1.0).abs().total_cmp(&(b.1 - 1.0).abs())).unwrap();
    eprintln!("far grass off refined grass at worst {:.1} % ({})", (worst.1 - 1.0).abs() * 100.0, worst.0);
    assert!((worst.1 - 1.0).abs() <= 0.05, "far grass {:.1} % off refined grass at a single sky ({})", (worst.1 - 1.0).abs() * 100.0, worst.0);
}

/// Known gap (WO28, 25 Dec 2026; the engine's): the sky's light is whole
/// W/m² (`fv_core::rad::Sky::sky_w_m2`), so in twilight, from 7 W/m² down
/// to 1 (the sun 0° to 3° under the horizon), each step of the skylight is
/// a seventh to a half of it. Since 27 Dec (fv-core `twilight::sky`) the
/// rest goes through the moon's µW/m² channel from overhead, so level
/// ground dims smoothly, but walls and anything lit from the side get the
/// whole watts only and still jump. Wanted: steps of a twentieth at most.
/// The cure: the sky's light in finer units in the engine (mW/m²).
#[test]
#[should_panic(expected = "twilight's light steps")]
fn twilight_sky_light_changes_by_less_than_a_twentieth_a_step() {
    let mut worst = 0.0f64;
    let mut last: Option<i64> = None;
    let mut e = 0.0f64;
    while e < 3.2 {
        // The measured twilight's skylight, the sun `e`° under the horizon.
        let sky = fv_core::twilight::clear_sky(-e, Sky::NIGHT.sun_dir);
        if let Some(l) = last { if l != sky.sky_w_m2 && l > 0 { worst = worst.max((l - sky.sky_w_m2).abs() as f64 / l as f64) } }
        last = Some(sky.sky_w_m2);
        e += 0.01;
    }
    assert!(worst <= 0.05, "twilight's light steps by {:.0} % at once", worst * 100.0);
}

// ---- WO28: a sweep's new shadows move the whole field together ------------

/// The screen's copy of a valley's drawing from its patches: each brick's
/// cells or blocks, and whether its sun's latest trace is an odd sweep's.
type Held = HashMap<u32, (bool, Vec<Drawn>)>;

fn hold(p: Option<valley::Patch>, held: &mut Held) {
    let Some(p) = p else { return };
    if p.reset { held.clear() }
    for (b, level, ds) in p.bricks { if ds.is_empty() { held.remove(&b); } else { held.insert(b, (level & valley::TRACED_ODD != 0, ds)); } }
}

/// The sun's share each held block is drawn with under `blend`, by brick
/// and cell or block.
fn drawn_suns(held: &Held, blend: [f32; 2]) -> HashMap<(u32, u16), f32> {
    let mut out = HashMap::new();
    for (b, (odd, ds)) in held {
        for d in ds { out.insert((*b, d.l), fv_draw::far_light::Shares { sun: d.sun, was: d.was, older: d.older, odd: *odd, ..Default::default() }.sun_drawn(blend)); }
    }
    out
}

/// The moon's share each held block is drawn with (not faded).
fn drawn_moons(held: &Held, _blend: [f32; 2]) -> HashMap<(u32, u16), f32> {
    held.iter().flat_map(|(b, (_, ds))| ds.iter().map(move |d| ((*b, d.l), share_of(d.moon)))).collect()
}

/// A clear night, the sun 30° down, a full moon `e` degrees up in the
/// south-east.
fn moon_at(e: f64) -> Sky {
    let (u, h) = (e.to_radians().sin(), e.to_radians().cos());
    let q = |v: f64| (v * 65_536.0) as i64;
    Sky { sun_dir: [q(0.5), q(0.7), q(0.5)], moon_uw_m2: 2_400, moon_dir: [-0.6 * h, 0.8 * h, -u].map(q), ..Sky::NIGHT }
}

/// A clear sky with the sun `e` degrees up in the south-west.
fn sun_at(e: f64) -> Sky {
    let (u, h) = (e.to_radians().sin(), e.to_radians().cos());
    Sky { sun_w_m2: (1000.0 * u.max(0.0).powf(0.6)) as i64, sun_dir: [-0.6 * h, -0.8 * h, -u].map(|x| (x * 65_536.0) as i64), sky_w_m2: (60.0 * u.max(0.0).sqrt()) as i64, ..Sky::NIGHT }
}

/// A valley drawn and settled with the sun at `e`, the screen's copy of
/// it, and how many bricks it draws. (The clock is left still: the traces
/// aim at the sun itself, not ahead, so they match a fresh drawing.)
fn settled_valley(e: f64) -> (fv_core::sim::Sim, valley::Valley, Held, usize) { settled_in(sun_at, e) }

fn settled_in(sky: fn(f64) -> Sky, e: f64) -> (fv_core::sim::Sim, valley::Valley, Held, usize) {
    let (mut sim, mut v) = valley::build(20, 7);
    v.set_detail(DETAIL_40CM);
    v.budget_ms = 0.0;
    sim.sky = sky(e);
    let mut held = Held::new();
    while v.unsummarised() + v.shadows_left() > 0 { hold(v.view(&sim).1, &mut held); v.fill(&sim, 1e9) }
    for _ in 0..valley::SETTLE_VIEWS as usize + 1 { hold(v.view(&sim).1, &mut held) }
    let n = held.len();
    (sim, v, held, n)
}

#[test]
fn a_sweeps_new_shadows_move_all_the_far_land_together() { sweeps_move_together(sun_at, drawn_suns, 12.0) }

/// Known gap (wo28, 2027-01-05): only the sun's shares are faded between
/// sweeps; the moon's are drawn as each brick's trace comes, so a front
/// of new moonlit shadow still crosses the land as the moon moves.
#[test]
#[should_panic(expected = "of the way")]
fn a_sweeps_new_moon_shadows_move_all_the_far_land_together() { sweeps_move_together(moon_at, drawn_moons, 12.0) }

/// Two sweeps, the sun (or moon) 3° lower before each: the first's traces
/// are drawn moving in while the second runs, a few bricks a view, and
/// every block whose share moved moves by the same fraction.
fn sweeps_move_together(sky: fn(f64) -> Sky, drawn_suns: fn(&Held, [f32; 2]) -> HashMap<(u32, u16), f32>, from: f64) {
    let (mut sim, mut v, mut held, bricks) = settled_in(sky, from);
    let sun_at = sky;
    let per_view = bricks.div_ceil(40).max(1);
    let mut e = from;
    let mut fractions = Vec::new();
    for sweep in 0..2 {
        e -= 3.0;
        sim.sky = sun_at(e);
        hold(v.view(&sim).1, &mut held);
        assert!(v.shadows_left() > 0, "a sweep starts");
        let start = drawn_suns(&held, v.far_blend());
        let which = v.far_blend()[1];
        let mut views = Vec::new();
        while v.shadows_left() > 0 {
            for _ in 0..per_view { v.fill(&sim, 0.0) }
            hold(v.view(&sim).1, &mut held);
            // (The view once it's done eases on toward the next.)
            if v.far_blend()[1] == which { views.push((drawn_suns(&held, v.far_blend()), v.shadows_left())) }
        }
        // Where the sweep takes the drawing.
        let end = drawn_suns(&held, [1.0, which]);
        if sweep == 0 { continue }
        // Blocks whose shadow moved between the sweeps, the nearest the
        // focus and the farthest among them.
        let moved: Vec<(u32, u16)> = start.keys().filter(|k| end.get(k).is_some_and(|b| (b - start[k]).abs() > 0.05)).copied().collect();
        assert!(moved.len() > 20, "only {} blocks' shadows moved", moved.len());
        let nb = v.nb;
        let dist = |b: u32| { let (x, y) = ((b as usize % nb[0]) as i64 - v.focus[0] as i64, (b as usize / nb[0] % nb[1]) as i64 - v.focus[1] as i64); x * x + y * y };
        let near = *moved.iter().min_by_key(|k| dist(k.0)).unwrap();
        let far = *moved.iter().max_by_key(|k| dist(k.0)).unwrap();
        assert!(dist(far.0) > dist(near.0) + 4, "the moved blocks are all as far from the focus");
        for (now, left) in &views {
            let f = |k: &(u32, u16)| (now[k] - start[k]) / (end[k] - start[k]);
            let (fn_, ff) = (f(&near), f(&far));
            // Every moved block by the same fraction, not only these two.
            let (lo, hi) = moved.iter().map(f).fold((f32::MAX, f32::MIN), |a, x| (a.0.min(x), a.1.max(x)));
            assert!(hi - lo < 1e-3, "{left} bricks left: blocks moved from {lo:.4} to {hi:.4} of the way (near {fn_:.4}, far {ff:.4})");
            fractions.push(fn_);
        }
    }
    // The fraction rose from none to all over the sweep, in steps.
    assert!(fractions.windows(2).all(|w| w[1] >= w[0] - 1e-6), "the drawing went back: {fractions:?}");
    assert!(fractions.len() > 5 && fractions[0] < 0.3 && *fractions.last().unwrap() > 0.9, "{fractions:?}");
}

#[test]
fn a_finished_sweep_settles_to_its_new_trace() {
    let (mut sim, mut v, mut held, _) = settled_valley(12.0);
    for e in [9.0, 6.0] {
        sim.sky = sun_at(e);
        hold(v.view(&sim).1, &mut held);
        assert!(v.shadows_left() > 0, "a sweep starts");
        while v.unsummarised() + v.shadows_left() > 0 { v.fill(&sim, 1e9); hold(v.view(&sim).1, &mut held) }
    }
    // Paused (the sun still): the drawing eases to the last sweep's
    // shadows, then is exactly a fresh trace's.
    let mut was = drawn_suns(&held, v.far_blend());
    for i in 0..valley::SETTLE_VIEWS as usize + 1 {
        hold(v.view(&sim).1, &mut held);
        let now = drawn_suns(&held, v.far_blend());
        let step = now.iter().map(|(k, s)| (s - was[k]).abs()).fold(0.0f32, f32::max);
        assert!(step < 0.5, "view {i}: a block's sun share jumped {step}");
        was = now;
    }
    assert_eq!(v.far_blend()[0], 1.0);
    let fresh: HashMap<(u32, u16), u8> = v.reference(&sim).into_iter().map(|(b, _, d)| ((b, d.l), d.sun)).collect();
    let drawn = drawn_suns(&held, v.far_blend());
    assert_eq!(drawn.len(), fresh.len());
    for (k, s) in &drawn { assert_eq!(*s, share_of(fresh[k]), "block {k:?}") }
}

#[test]
fn no_sweep_draws_the_far_sun_as_before() {
    // A fresh drawing has no history: every block its latest share, at
    // whatever blend the view gives (and with none).
    let (_, v, held, _) = settled_valley(30.0);
    assert_eq!(v.far_blend()[0], 1.0);
    for blend in [v.far_blend(), [0.0, 0.0], [0.0, 1.0], [0.5, 2.0]] {
        let drawn = drawn_suns(&held, blend);
        for (b, (_, ds)) in &held { for d in ds { assert_eq!(drawn[&(*b, d.l)], share_of(d.sun)) } }
    }
}

#[test]
fn a_jump_of_the_clock_draws_its_new_shadows_at_once() {
    // The sun 20° lower at once (over the 10° a turning sun never makes
    // between sweeps): no fade, each trace drawn as it comes, and the
    // sweep's end exactly a fresh trace, with no views to ease over.
    let (mut sim, mut v, mut held, _) = settled_valley(30.0);
    sim.sky = sun_at(10.0);
    hold(v.view(&sim).1, &mut held);
    assert!(v.shadows_left() > 0, "a sweep starts");
    assert_eq!(v.far_blend(), [0.0, 0.0], "drawn at once");
    while v.unsummarised() + v.shadows_left() > 0 { v.fill(&sim, 1e9) }
    hold(v.view(&sim).1, &mut held);
    let fresh: HashMap<(u32, u16), u8> = v.reference(&sim).into_iter().map(|(b, _, d)| ((b, d.l), d.sun)).collect();
    let drawn = drawn_suns(&held, v.far_blend());
    assert_eq!(drawn.len(), fresh.len());
    let off = drawn.iter().filter(|(k, s)| **s != share_of(fresh[k])).count();
    assert_eq!(off, 0, "{off} blocks not at the fresh trace after the jump's sweep");
    // And a small turn after it fades again.
    sim.sky = sun_at(7.0);
    hold(v.view(&sim).1, &mut held);
    assert!(v.shadows_left() > 0 && v.far_blend()[1] != 0.0, "{:?}", v.far_blend());
}

#[test]
fn a_jump_of_the_clock_mid_sweep_draws_its_new_shadows_at_once() {
    // The sun 3° lower, its sweep half done, then the clock jumped (the
    // sun at 10°): the sweep starts again toward the new sun, no block is
    // drawn moving away from the new shadows, and once it ends every block
    // is the fresh trace (none left from before the jump).
    let (mut sim, mut v, mut held, bricks) = settled_valley(50.0);
    sim.sky = sun_at(47.0);
    hold(v.view(&sim).1, &mut held);
    while v.shadows_left() > bricks / 2 { v.fill(&sim, 0.0) }
    hold(v.view(&sim).1, &mut held);
    assert!(v.far_blend()[1] != 0.0, "fading, before the jump");
    sim.sky = sun_at(10.0);
    hold(v.view(&sim).1, &mut held);
    let fresh: HashMap<(u32, u16), f32> = v.reference(&sim).into_iter().map(|(b, _, d)| ((b, d.l), share_of(d.sun))).collect();
    assert!(v.shadows_left() + 2 >= bricks, "the sweep starts again: {} of {bricks} left", v.shadows_left());
    let off = |held: &Held, blend| drawn_suns(held, blend).into_iter().map(|(k, s)| (k, (s - fresh.get(&k).copied().unwrap_or(s)).abs())).collect::<HashMap<_, _>>();
    let mut was = off(&held, v.far_blend());
    let per_view = bricks.div_ceil(20).max(1);
    while v.shadows_left() > 0 {
        assert_eq!(v.far_blend(), [0.0, 0.0], "drawn at once while the jump's sweep runs");
        for _ in 0..per_view { v.fill(&sim, 0.0) }
        hold(v.view(&sim).1, &mut held);
        let now = off(&held, v.far_blend());
        for (k, d) in &now { if let Some(w) = was.get(k) { assert!(*d <= *w + 1e-6, "block {k:?} drawn further from the new shadows: {w} to {d}") } }
        was = now;
    }
    hold(v.view(&sim).1, &mut held);
    let drawn = drawn_suns(&held, v.far_blend());
    let stale = drawn.iter().filter(|(k, s)| fresh.get(k).is_some_and(|f| *f != **s)).count();
    assert_eq!(stale, 0, "{stale} blocks still drawn with a trace from before the jump");
}

#[test]
fn zooming_in_mid_sweep_fades_on_with_the_rest() {
    // Half through a sweep's fade, the view goes to 10 cm: each brick
    // redrawn finer is drawn as the 40 cm block it was (its fade carried
    // over), not jumping to its latest trace while the rest still fade.
    let (mut sim, mut v, mut held, bricks) = settled_valley(12.0);
    for e in [9.0, 6.0] {
        sim.sky = sun_at(e);
        hold(v.view(&sim).1, &mut held);
        let stop = if e == 9.0 { 0 } else { bricks / 2 };
        while v.unsummarised() + v.shadows_left() > stop { v.fill(&sim, 0.0) }
        hold(v.view(&sim).1, &mut held);
    }
    let b0 = v.far_blend();
    assert!(b0[1] != 0.0 && b0[0] > 0.2 && b0[0] < 0.8, "{b0:?}");
    let coarse = drawn_suns(&held, b0);
    v.set_detail(fv_wasm::valley::DETAIL_10CM);
    while v.far_blend() == b0 && v.unsummarised() > 0 { v.fill(&sim, 0.0) }
    hold(v.view(&sim).1, &mut held);
    let fine = drawn_suns(&held, b0);
    let (mut same, mut moved, mut n) = (0, 0, 0);
    for ((b, l), s) in &fine {
        if *l < 8 && held[b].1.len() <= 8 { continue }
        let q = (l % 8) / 4 + 2 * ((l / 8 % 8) / 4) + 4 * ((l / 64) / 4);
        let Some(c) = coarse.get(&(*b, q)) else { continue };
        n += 1;
        if s == c { same += 1 } else { moved += 1 }
    }
    assert!(n > 1000, "only {n} fine cells under blocks");
    assert_eq!(moved, 0, "{moved} of {n} fine cells drawn other than the block they were ({same} the same)");
}

#[test]
fn zooming_out_mid_sweep_fades_on_with_the_rest() {
    // Half through a sweep's fade at 10 cm, the view goes to 40 cm: each
    // block is drawn as the fine cells it was (their mean share, its fade
    // carried over), not jumping to its latest trace while the rest fade.
    let (mut sim, mut v) = valley::build(20, 7);
    v.set_detail(fv_wasm::valley::DETAIL_10CM);
    v.budget_ms = 0.0;
    sim.sky = sun_at(12.0);
    let mut held = Held::new();
    while v.unsummarised() + v.shadows_left() > 0 { hold(v.view(&sim).1, &mut held); v.fill(&sim, 1e9) }
    for _ in 0..valley::SETTLE_VIEWS as usize + 1 { hold(v.view(&sim).1, &mut held) }
    let bricks = held.len();
    for e in [9.0, 6.0] {
        sim.sky = sun_at(e);
        hold(v.view(&sim).1, &mut held);
        let stop = if e == 9.0 { 0 } else { bricks / 2 };
        while v.unsummarised() + v.shadows_left() > stop { v.fill(&sim, 0.0) }
        hold(v.view(&sim).1, &mut held);
    }
    let b0 = v.far_blend();
    assert!(b0[1] != 0.0 && b0[0] > 0.2 && b0[0] < 0.8, "{b0:?}");
    let fine = drawn_suns(&held, b0);
    v.set_detail(DETAIL_40CM);
    while v.far_blend() == b0 && v.unsummarised() > 0 { v.fill(&sim, 0.0) }
    hold(v.view(&sim).1, &mut held);
    let coarse = drawn_suns(&held, b0);
    let eighth = |l: u16| (l % 8) / 4 + 2 * ((l / 8 % 8) / 4) + 4 * ((l / 64) / 4);
    let (mut off, mut n) = (0, 0);
    for ((b, q), c) in &coarse {
        if *q >= 8 { continue }
        let cells: Vec<f32> = fine.iter().filter(|((fb, l), _)| fb == b && eighth(*l) == *q).map(|(_, s)| *s).collect();
        if cells.is_empty() { continue }
        let mean = cells.iter().sum::<f32>() / cells.len() as f32;
        n += 1;
        // (Each share is held in 255ths.)
        if (c - mean).abs() > 1.5 / 255.0 { off += 1 }
    }
    assert!(n > 500, "only {n} blocks over fine cells");
    assert_eq!(off, 0, "{off} of {n} blocks drawn other than the fine cells they were");
}

/// A change mid-sweep (a 2 m stone pillar put up on open ground, the sun
/// 17° up) has its new far shadow drawn as soon as the bricks round it
/// are, nearest the focus first, fading with the land round it from the
/// sun's earlier way to the new: not waiting for the sweep (a felled
/// tree's or a dug pit's old shadow stayed until the sweep was done and
/// settled, 20-28 s), and every brick its shadow reaches is drawn again
/// (a low sun's shadow crosses several bricks a layer; some were missed).
#[test]
fn a_change_mid_sweep_draws_its_new_shadow_at_once() {
    let mut s = fv_wasm::sandbox::Sandbox::generated(20, 7).unwrap();
    s.set_detail(DETAIL_40CM as u32);
    s.sim_mut().sky = sun_at(20.0);
    let mut held = Held::new();
    let bricks = {
        let (v, sim) = s.valley_with_sim(); let v = v.unwrap();
        v.budget_ms = 0.0;
        while v.unsummarised() + v.shadows_left() > 0 { hold(v.view(sim).1, &mut held); v.fill(sim, 1e9) }
        for _ in 0..valley::SETTLE_VIEWS as usize + 1 { hold(v.view(sim).1, &mut held) }
        held.len()
    };
    let per_view = bricks.div_ceil(40).max(1);
    // A sweep starts (the sun 3° lower) and gets a third of the way.
    s.sim_mut().sky = sun_at(17.0);
    {
        let (v, sim) = s.valley_with_sim(); let v = v.unwrap();
        hold(v.view(sim).1, &mut held);
        assert!(v.shadows_left() > 0, "a sweep starts");
        for _ in 0..13 { for _ in 0..per_view { v.fill(sim, 0.0) } hold(v.view(sim).1, &mut held) }
        assert!(v.shadows_left() > 0, "mid-sweep");
    }
    // The pillar, 4 m from the middle toward the sun's side, on the soil
    // (`ground` is the grass's top, which bears nothing: put there, it
    // falls and lies as a loose piece, out of the grid).
    let size = s.size();
    let (x, y) = (size[0] as i32 / 2 + 40, size[1] as i32 / 2 + 40);
    let z = s.ground(x, y);
    // (A fresh drawing without it, under the same sky.)
    let without: HashMap<(u32, u16), f32> = { let (v, sim) = s.valley_with_sim(); v.unwrap().reference(sim).into_iter().map(|(b, _, d)| ((b, d.l), share_of(d.sun))).collect() };
    s.put_box(x, y, z - 1, x + 3, y + 3, z + 18, "solid", fv_core::substance::STONE, true, 0, 15.0).unwrap();
    let mut landed = false;
    for _ in 0..200 { s.step(1); if s.sim().world.get(x as usize, y as usize, z as usize + 18).substance == fv_core::substance::STONE { landed = true; break } }
    assert!(landed, "the pillar went up");
    let (v, sim) = s.valley_with_sim(); let v = v.unwrap();
    let fresh: HashMap<(u32, u16), f32> = v.reference(sim).into_iter().map(|(b, _, d)| ((b, d.l), share_of(d.sun))).collect();
    // Its new shadow: blocks whose share it moved, drawn as 40 cm blocks
    // with it and without (its own refined bricks are drawn from their
    // cells instead). The rest of the land fades to the new sun with the
    // sweep, as before.
    let shadow: Vec<(u32, u16)> = fresh.keys().filter(|k| without.get(k).is_some_and(|b| (b - fresh[k]).abs() > 0.3)).copied().collect();
    assert!(shadow.len() >= 4, "only {} blocks in the pillar's shadow", shadow.len());
    let left = v.shadows_left();
    let latest = |held: &Held, k: &(u32, u16)| held.get(&k.0).and_then(|(_, ds)| ds.iter().find(|d| d.l == k.1)).map(|d| (share_of(d.sun), share_of(d.was)));
    let mut views = 0;
    loop {
        for _ in 0..per_view { v.fill(sim, 0.0) }
        hold(v.view(sim).1, &mut held);
        views += 1;
        // Every block of it traced with it (its latest share the fresh
        // drawing's).
        if shadow.iter().all(|k| latest(&held, k).is_some_and(|(s, _)| (s - fresh[k]).abs() < 1.5 / 255.0)) { break }
        assert!(views < 60, "after {views} views ({} bricks of the sweep left) the pillar's shadow isn't all traced", v.shadows_left());
    }
    // Drawn: fading from its trace toward the sun's earlier way (made again
    // with the pillar) to the new, as the land round it is. Where the two
    // agree, as the fresh drawing at once: most of it, the sun 3° lower.
    let now = drawn_suns(&held, v.far_blend());
    let mut at_once = 0;
    for k in &shadow {
        let (s, w) = latest(&held, k).unwrap();
        let d = now[k];
        assert!(d >= s.min(w) - 1e-3 && d <= s.max(w) + 1e-3, "block {k:?} drawn {d:.3}, not between its traces {w:.3} and {s:.3}");
        if (d - fresh[k]).abs() < 0.1 { at_once += 1 }
    }
    eprintln!("the pillar's shadow ({} blocks) traced after {views} views, {} of the sweep's {left} bricks left; {at_once} drawn as the fresh drawing at once", shadow.len(), v.shadows_left());
    assert!(2 * at_once > shadow.len(), "only {at_once} of {} blocks of the new shadow drawn at once", shadow.len());
    // (The bricks round it are drawn first, a few views' worth: the engine
    // refines a margin round an edit, and each is drawn again.)
    assert!(4 * v.shadows_left() >= 3 * left, "traced only once the sweep was {} of {left} bricks on", left - v.shadows_left());
}

/// Seen close up (10 cm), a pillar taken away takes its whole shadow with
/// it at once, the sun still (no sweep to retrace it): the bricks it shaded
/// beyond its neighbours too, though at 10 cm its own refined bricks draw
/// nothing of the valley's.
#[test]
fn a_pillar_taken_away_close_up_takes_its_shadow() {
    let mut s = fv_wasm::sandbox::Sandbox::generated(20, 7).unwrap();
    s.set_detail(if std::env::var("ZZ40").is_ok() { DETAIL_40CM } else { fv_wasm::valley::DETAIL_10CM } as u32);
    s.sim_mut().sky = sun_at(20.0);
    let size = s.size();
    let (x, y) = (size[0] as i32 / 2 + 40, size[1] as i32 / 2 + 40);
    let z = s.ground(x, y);
    let settle = |s: &mut fv_wasm::sandbox::Sandbox, held: &mut Held| {
        let (v, sim) = s.valley_with_sim(); let v = v.unwrap();
        v.budget_ms = 0.0;
        while v.unsummarised() + v.shadows_left() > 0 { hold(v.view(sim).1, held); v.fill(sim, 1e9) }
        hold(v.view(sim).1, held);
    };
    let mut held = Held::new();
    settle(&mut s, &mut held);
    let without: HashMap<(u32, u16), f32> = { let (v, sim) = s.valley_with_sim(); v.unwrap().reference(sim).into_iter().map(|(b, _, d)| ((b, d.l), share_of(d.sun))).collect() };
    // (On the soil, as above.)
    s.put_box(x, y, z - 1, x + 7, y + 7, z + 14, "solid", fv_core::substance::STONE, true, 0, 15.0).unwrap();
    let mut up = false;
    for _ in 0..200 { s.step(1); if s.sim().world.get(x as usize, y as usize, z as usize + 14).substance == fv_core::substance::STONE { up = true; break } }
    assert!(up, "the pillar went up");
    settle(&mut s, &mut held);
    let with: HashMap<(u32, u16), f32> = { let (v, sim) = s.valley_with_sim(); v.unwrap().reference(sim).into_iter().map(|(b, _, d)| ((b, d.l), share_of(d.sun))).collect() };
    let shadow: Vec<(u32, u16)> = with.keys().filter(|k| without.get(k).is_some_and(|b| (b - with[k]).abs() > 0.3)).copied().collect();
    assert!(shadow.len() >= 20, "only {} cells in the pillar's shadow", shadow.len());
    let latest = |held: &Held, k: &(u32, u16)| held.get(&k.0).and_then(|(_, ds)| ds.iter().find(|d| d.l == k.1)).map(|d| share_of(d.sun));
    let shaded_n = |held: &Held| shadow.iter().filter(|k| latest(held, k).is_some_and(|s| (s - with[*k]).abs() < 1.5 / 255.0)).count();
    // (Drawn as `view` sees it: the engine's edits are read every tenth
    // tick.)
    for _ in 0..30 {
        if 2 * shaded_n(&held) > shadow.len() { break }
        s.step(1);
        settle(&mut s, &mut held);
    }
    let shaded = shaded_n(&held);
    assert!(2 * shaded > shadow.len(), "the pillar's shadow drawn on only {shaded} of {} cells", shadow.len());
    // It still stands (in the grid, not fallen).
    assert_eq!(s.sim().world.get(x as usize, y as usize, z as usize + 14).substance, fv_core::substance::STONE, "the pillar stands");
    s.put_box(x, y, z - 1, x + 7, y + 7, z + 14, "air", 0, false, 0, 15.0).unwrap();
    let mut gone = false;
    for _ in 0..200 { s.step(1); if s.sim().world.get(x as usize, y as usize, z as usize + 14).substance != fv_core::substance::STONE { gone = true; break } }
    assert!(gone, "the pillar came down");
    // (Drawn as `view` sees it: the engine's edits are read every tenth
    // tick.)
    for _ in 0..10 { s.step(1); settle(&mut s, &mut held) }
    // (As a fresh drawing now: as without it, but where its cells fell.)
    let after: HashMap<(u32, u16), f32> = { let (v, sim) = s.valley_with_sim(); v.unwrap().reference(sim).into_iter().map(|(b, _, d)| ((b, d.l), share_of(d.sun))).collect() };
    let back = shadow.iter().filter(|k| after.get(k).is_some_and(|a| (a - without[*k]).abs() < 1.5 / 255.0)).count();
    assert!(10 * back >= 9 * shadow.len(), "only {back} of {} cells of the shadow lit again in a fresh drawing", shadow.len());
    let left: Vec<_> = shadow.iter().filter(|k| latest(&held, k).zip(after.get(k)).is_some_and(|(s, a)| (s - a).abs() > 1.5 / 255.0)).collect();
    eprintln!("the pillar's shadow: {} cells; {} still shaded once it's gone", shadow.len(), left.len());
    assert!(left.is_empty(), "{} of {} cells of the shadow still drawn once the pillar is gone, e.g. {:?}", left.len(), shadow.len(), left.first());
}

/// Refined ground (the simulation's packets) against the far land's shares
/// on the same open tops, from twilight bright enough for whole packets
/// down to deep twilight, where the picture draws the shares
/// ([`valley::Valley::near_weight`]): the mean light of the tops drawn and
/// as the shares give it, and how much the tops differ cell to cell.
fn near_rows() -> Vec<(f64, f64, f64, f32, usize)> {
    use fv_core::sim::{Command, Fill, Scheduled};
    [30.0, 10.0, 5.0, 3.0, 2.0, 1.0, 0.6, 0.3, 0.15, 0.1, 0.03, 0.003].iter().map(|&w_m2: &f64| {
        let (mut sim, mut v) = valley::build(20, 7);
        let (cx, cy) = (sim.world.nx / 2, sim.world.ny / 2);
        for d in 0..25u32 {
            let (x, y) = (cx - 16 + d as usize % 5 * 8, cy - 16 + d as usize / 5 * 8);
            let z = (0..sim.world.nz).rev().find(|&z| v.quiet_light(&sim, x as i64, y as i64, z as i64).is_some()).unwrap() + 3;
            sim.schedule(Scheduled { tick: sim.world.tick, peer: 0, seq: d, command: Command::Put { x: x as u16, y: y as u16, z: z as u16, fill: Fill::Air, t: fv_core::units::celsius(10) } });
        }
        sim.step();
        // Twilight, as the game gives it (fv-wasm example `seam_sky`):
        // whole W/m² of skylight, under 1 W/m² through the moon's channel,
        // overhead.
        sim.sky = if w_m2 >= 1.0 { Sky { sky_w_m2: w_m2.round() as i64, ..Sky::NIGHT } } else { Sky { moon_uw_m2: (w_m2 * 1e6) as i64, ..Sky::NIGHT } };
        for _ in 0..8 { sim.step() }
        let (view, _) = v.view(&sim);
        let (mut s, mut q, mut off, mut black, mut tops) = (0.0f64, 0.0f64, 0.0f64, 0usize, 0usize);
        let m = 12;
        for z in 0..view.nz - 1 { for y in m..view.ny.saturating_sub(m) { for x in m..view.nx.saturating_sub(m) {
            let c = &view.cells[(z * view.ny + y) * view.nx + x];
            if c.kind == fv_core::view::AIR || view.cells[((z + 1) * view.ny + y) * view.nx + x].kind != fv_core::view::AIR { continue }
            let Some(l) = v.quiet_light(&sim, view.at[0] as i64 + x as i64, view.at[1] as i64 + y as i64, view.at[2] as i64 + z as i64) else { continue };
            let (a, b) = (c.light.iter().sum::<f32>() as f64, l.iter().sum::<f32>() as f64);
            s += a; q += b; off += (a - b).abs(); tops += 1;
            if a <= 0.0 { black += 1 }
        }}}
        assert!(tops > 100, "{w_m2} W/m²: only {tops} tops");
        let k = tops as f64;
        eprintln!("{w_m2:6.3} W/m² (near weight {:.2}): {tops} tops, drawn {:.3e}, shares {:.3e} W/m², ×{:.3}; cell by cell {:.1} % off; {black} black", v.near_weight(), s / k, q / k, s / q.max(1e-12), off / q.max(1e-12) * 100.0);
        (w_m2, s / q.max(1e-12), off / q.max(1e-12), v.near_weight(), black)
    }).collect()
}

/// Close up, the ground is drawn by the packets while there are enough of
/// them and by the far land's shares once there aren't: where both are
/// good (packets alone, 1 W/m² and up) they agree within the packets'
/// noise (5 %, on average: cell by cell the packets' skylight is uneven,
/// 70 % off the shares, and a quarter of open grass tops get none of it:
/// the simulation's, to look into); handing over, the light drawn never
/// moves more than that off the shares; and under 1 W/m² (skylight in
/// whole watts gone) the ground is drawn by its shares alone: none of it
/// black, no speckle.
#[test]
fn near_ground_hands_over_from_packets_to_shares_without_a_seam() {
    let rows = near_rows();
    for &(w, r, _, nw, _) in &rows {
        if nw == 0.0 { assert!((r - 1.0).abs() <= 0.05, "at {w} W/m² the packets ×{r:.3} the shares") }
        assert!((r - 1.0).abs() <= 0.05, "at {w} W/m² the drawn ground ×{r:.3} the shares (near weight {nw:.2})");
    }
    assert!(rows.iter().any(|r| r.3 == 0.0) && rows.iter().any(|r| r.3 == 1.0) && rows.iter().any(|r| r.3 > 0.2 && r.3 < 0.8), "the skies cover packets, both and shares");
    for &(w, _, off, nw, black) in &rows { if w < 1.0 { assert!(black == 0 && nw == 1.0 && off < 0.01, "at {w} W/m² {black} tops black, drawn {:.1} % off the shares", off * 100.0) } }
}

/// In deep twilight, with the ground close up drawn by its shares, a grass
/// fire still lights the ground round it by the simulation's packets: its
/// light isn't handed over (only the sun's, moon's and sky's is).
#[test]
fn firelight_close_up_stays_the_packets_in_deep_twilight() {
    let mut s = fv_wasm::sandbox::Sandbox::generated(16, 7).unwrap();
    s.set_detail(fv_wasm::valley::DETAIL_10CM as u32);
    s.sim_mut().sky = Sky { moon_uw_m2: 3000, ..Sky::NIGHT };
    let size = s.size();
    let (cx, cy) = (size[0] as i32 / 2, size[1] as i32 / 2);
    let gz = s.ground(cx, cy);
    for _ in 0..40 { for d in 0..16 { s.heat(cx + d % 4, cy + d / 4, gz, 400); } s.step(1); }
    let (v, sim) = s.valley_with_sim(); let v = v.unwrap();
    let (view, _) = v.view(sim);
    assert_eq!(v.near_weight(), 1.0, "deep twilight: the near ground by its shares");
    let (mut lit, mut tops) = (0, 0);
    for z in 0..view.nz - 1 { for y in 0..view.ny { for x in 0..view.nx {
        let c = &view.cells[(z * view.ny + y) * view.nx + x];
        if c.kind == fv_core::view::AIR || view.cells[((z + 1) * view.ny + y) * view.nx + x].kind != fv_core::view::AIR { continue }
        let (gx, gy, gz) = (view.at[0] + x as i32, view.at[1] + y as i32, view.at[2] + z as i32);
        if (gx - cx - 2).pow(2) + (gy - cy - 2).pow(2) > 30 * 30 { continue }
        let Some(q) = v.quiet_light(sim, gx as i64, gy as i64, gz as i64) else { continue };
        tops += 1;
        if c.light.iter().sum::<f32>() > 100.0 * q.iter().sum::<f32>() { lit += 1 }
    }}}
    eprintln!("{lit} of {tops} open tops within 3 m of the fire lit by it (over 100× the twilight)");
    assert!(tops > 50 && 4 * lit > tops, "only {lit} of {tops} open tops round the fire lit by it");
}

/// Close up, by day (the sun 3° up), a bare branch of twigs too thin for
/// the simulation's light to meet, in open air, is drawn by its shares
/// (as the far land): none of it black, and each twig as its shares give
/// it (WO32's birch branch, black 12 cells from any leaf, 27 Dec).
#[test]
fn a_bare_branch_close_up_is_lit_by_its_shares_by_day() {
    use fv_core::sim::{Command, Fill, Scheduled};
    let (mut sim, mut v) = valley::build(20, 7);
    let (cx, cy) = (sim.world.nx / 2, sim.world.ny / 2);
    let top = (0..sim.world.nz).rev().find(|&z| v.quiet_light(&sim, cx as i64, cy as i64, z as i64).is_some()).unwrap();
    let branch: Vec<[usize; 3]> = (0..6).map(|i| [cx + 3 - i, cy - 3 + i, top + 9 + i]).collect();
    for (k, c) in branch.iter().enumerate() { sim.schedule(Scheduled { tick: sim.world.tick, peer: 0, seq: k as u32, command: Command::Put { x: c[0] as u16, y: c[1] as u16, z: c[2] as u16, fill: Fill::Air, t: fv_core::units::celsius(8) } }) }
    for _ in 0..12 { sim.step() }
    let t = fv_core::units::celsius(8);
    let twig = fv_core::cell::Cell::solid_of(fv_core::substance::KINDLING, 20, 500, t, &sim.world.subs);
    assert!(fv_core::view::unseen_by_light(&twig, &sim.world.subs));
    for c in &branch { assert!(sim.world.try_idx(c[0], c[1], c[2]).is_some(), "refined at {c:?}"); sim.world.set(c[0], c[1], c[2], twig) }
    let e = 3f64.to_radians();
    sim.sky = Sky { sun_w_m2: 60, sun_dir: [-e.cos(), 0.0, -e.sin()].map(|v| (v * 65536.0) as i64), sky_w_m2: 12, ..Sky::NIGHT };
    for _ in 0..8 { sim.step() }
    let (view, _) = v.view(&sim);
    assert_eq!(v.near_weight(), 0.0, "day: packets for the rest");
    for c in &branch {
        let o = ((c[2] - view.at[2] as usize) * view.ny + c[1] - view.at[1] as usize) * view.nx + c[0] - view.at[0] as usize;
        let l = view.cells[o].light;
        let q = v.quiet_light(&sim, c[0] as i64, c[1] as i64, c[2] as i64).expect("an open twig");
        assert!(l.iter().all(|&b| b > 0.0), "twig at {c:?} drawn black");
        for k in 0..3 { assert!((l[k] - q[k]).abs() <= 1e-3 * q[k].max(1e-6), "twig at {c:?} drawn {l:?}, its shares {q:?}") }
    }
}

/// A campfire close up at -6° (twilight 0.03 W/m², the ground by its
/// shares): every open top is drawn as its shares plus the fire's light
/// (never under the shares: the twilight's packets taken out, not the
/// fire's), and the fire lights the ground round it. (Without a fire, the
/// same sky draws each top exactly as its shares, the twilight's packets
/// all taken out: `near_ground_hands_over_from_packets_to_shares_without_a_seam`.)
#[test]
fn a_campfire_at_minus_six_adds_its_light_once() {
    let mut s = fv_wasm::sandbox::Sandbox::generated(16, 7).unwrap();
    s.set_detail(fv_wasm::valley::DETAIL_10CM as u32);
    s.sim_mut().sky = Sky { moon_uw_m2: 30_000, ..Sky::NIGHT };
    let size = s.size();
    let (cx, cy) = (size[0] as i32 / 2, size[1] as i32 / 2);
    let gz = s.ground(cx, cy);
    // (6 × 6 cells lit, round where 4 × 4 were, since the lit rule's
    // version 4: its grass fire is weaker, each cell going out once its
    // fuel is spent, and 4 × 4 lit 227 of the 317 tops within 1 m against
    // main's 262. This changes the fire, not the bar.)
    for _ in 0..40 { for d in 0..36 { s.heat(cx - 1 + d % 6, cy - 1 + d / 6, gz, 400); } s.step(1); }
    let (v, sim) = s.valley_with_sim(); let v = v.unwrap();
    let (view, _) = v.view(sim);
    assert_eq!(v.near_weight(), 1.0);
    let (mut near_lit, mut near_n, mut tops) = (0, 0, 0);
    for z in 0..view.nz - 1 { for y in 0..view.ny { for x in 0..view.nx {
        let c = &view.cells[(z * view.ny + y) * view.nx + x];
        if c.kind == fv_core::view::AIR || view.cells[((z + 1) * view.ny + y) * view.nx + x].kind != fv_core::view::AIR { continue }
        let (gx, gy, gz) = (view.at[0] + x as i32, view.at[1] + y as i32, view.at[2] + z as i32);
        let Some(q) = v.quiet_light(sim, gx as i64, gy as i64, gz as i64) else { continue };
        let (l, q) = (c.light.iter().sum::<f32>(), q.iter().sum::<f32>());
        let d2 = (gx - cx - 2).pow(2) + (gy - cy - 2).pow(2);
        assert!(l >= q * (1.0 - 1e-4), "an open top at {:?} drawn {l:.3e} under its shares {q:.3e}", (gx, gy, gz));
        // (Within a metre: the grass fire's light falls off fast, and since
        // flames send a fixed 30 % of their heat as light the fire is
        // smaller after these ticks; half the tops within 2 m were lit
        // before, 44 % now.)
        if d2 <= 10 * 10 { near_n += 1; if l > 10.0 * q { near_lit += 1 } }
        tops += 1;
    }}}
    eprintln!("at -6°: {tops} open tops none under its shares; {near_lit} of {near_n} within 1 m of the fire lit by it (over 10× the twilight)");
    assert!(near_n > 20 && 4 * near_lit > 3 * near_n, "the fire lights only {near_lit} of {near_n} tops round it");
}
