//! Known gap (lead notes l7wt, 2sn7, jod7; store `research/mind-lab/runs/wayback-8/`,
//! `runs/wayback-year/`): evenings heading home waver. Of the adults over 1 km out at 15 h whose
//! evening ends with a fall (the last move of 300 m or more, read back from 22 h, is toward the
//! place held, or else the hut), the share that wavered: fell 300 m toward it, rose 300 m and fell
//! 300 m again, not after arriving within 300 m, and not on the way to eat or drink (kind 4 in
//! `wv_probe`). On the base it is 14.1% (seeds 3-8, 150 days from 20 March) and 9.5-12.1% over a
//! year (seeds 1-3). `wayback` made it more (15.4%) and stays off: it is no cure. It is closed when
//! the share is at most 5% (a marked guess) on seeds 1-2 over 20 days from 20 March.
use fv_mind_lab::store::Store;
use fv_mind_lab::wild::bridge::{CELL, ORIGIN};
use fv_mind_lab::wild::fixed::dist;
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM};
use fv_mind_lab::wild::world::{What, DAY_S};

/// (Evenings ending with a fall, and of them those that wavered.)
fn wavering(parts: &str, seed: u64, days: u64) -> (u64, u64) {
    let mut s = Sim::build(&Spec::new(&expand_mode(&format!("{GAME_ARM}{parts}")), seed, days as u32 + 1));
    let o: Vec<usize> = (0..s.folk.len()).collect();
    let huts: Vec<(u8, i32, i32)> = s.w.places.iter().filter_map(|q| if let What::Hut(v) = q.what { Some((v, q.x, q.y)) } else { None }).collect();
    let mut tr: Vec<Vec<(i32, i32, Option<(i32, i32)>, bool)>> = vec![];
    let (mut fall, mut wav) = (0, 0);
    while s.w.t / DAY_S < days {
        s.step(1, &o);
        let tod = s.w.t % DAY_S;
        if s.w.t / DAY_S < 3 { continue; }
        if tr.len() < s.w.bodies.len() { tr.resize(s.w.bodies.len(), vec![]); }
        if (15 * 3600..22 * 3600).contains(&tod) {
            for i in 0..s.w.bodies.len().min(s.folk.len()) {
                let b = &s.w.bodies[i];
                if !b.alive || b.wanderer || s.w.age(i) < 16 * 365 { continue; }
                let v = &s.folk[i];
                let held = (v.ext26.hold != u32::MAX).then(|| v.p.m.store.anchor_xy(v.ext26.hold)).flatten().and_then(|(cx, cy)| {
                    let h = huts.iter().find(|h| h.0 == b.village)?;
                    let m = |c: i32| (c as i64 - ORIGIN) * CELL * b.pace as i64 / 1000;
                    Some((h.1 + m(cx) as i32, h.2 + m(cy) as i32))
                });
                let w = &v.p.m.last.why;
                tr[i].push((b.x, b.y, held, w.starts_with("eat") || w.starts_with("drink") || w.starts_with("desperate")));
            }
        }
        if tod != 22 * 3600 - 240 { continue; }
        for i in 0..s.w.bodies.len().min(s.folk.len()) {
            let t = std::mem::take(&mut tr[i]);
            if t.len() < 10 { continue; }
            let Some(h) = huts.iter().find(|h| h.0 == s.w.bodies[i].village) else { continue };
            let tg = t.iter().find_map(|x| x.2).unwrap_or((h.1, h.2));
            let d: Vec<i64> = t.iter().map(|x| dist((x.0 - tg.0) as i64, (x.1 - tg.1) as i64)).collect();
            let dh = dist((t[0].0 - h.1) as i64, (t[0].1 - h.2) as i64);
            if d[0] <= 1000 && dh <= 1000 { continue; }
            let last = *d.last().unwrap();
            if !d.iter().rev().find(|&&x| (x - last).abs() >= 300).is_some_and(|&x| x > last) { continue; }
            fall += 1;
            if d[0] <= 1000 { continue; }
            // (Fell 300, rose 300, fell 300 again: the first fall's low point and the rise's end.)
            let (mut st, mut r, mut lo, mut rise, mut done) = (0u8, d[0], 0usize, 0usize, false);
            for (k, &x) in d.iter().enumerate() {
                match st {
                    0 => if x <= r - 300 { st = 1; r = x; lo = k; } else { r = r.max(x); },
                    1 => if x >= r + 300 { st = 2; rise = k; r = x; } else if x < r { r = x; lo = k; },
                    _ => if x <= r - 300 { done = true; break; } else { r = r.max(x); },
                }
            }
            if done && d[lo] > 300 && !t[lo..=rise].iter().any(|x| x.3) { wav += 1; }
        }
    }
    (fall, wav)
}

#[test]
#[should_panic(expected = "evenings heading home waver")]
fn evenings_heading_home_seldom_waver() {
    let mut b = (0, 0);
    for seed in [1, 2] { let x = wavering("", seed, 20); b = (b.0 + x.0, b.1 + x.1); }
    eprintln!("base {b:?}");
    assert!(b.0 > 50, "enough evenings: {b:?}");
    // (At most 1 in 20: a marked guess, no measure of foragers' evening walks found.)
    assert!(b.1 * 20 <= b.0, "evenings heading home waver: {} of {} ({}%), at most 5% wanted", b.1, b.0, b.1 * 100 / b.0);
}
