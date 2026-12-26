//! pos_error: how wrong each person is about where they are (a measure: reads only).
//! Each day: the error between where a mind believes it is (`Mental::me`) and where its body is, in
//! cells of its own map (the larger axis, unrounded), as the median and worst tenth over the living, sampled
//! hourly; jumps of 2 cells or more in one tick; and person-hours at night (22:00-05:00) believing
//! I am at my camp's cell when I am more than a cell from it ("thought I was home"); and people
//! more than two cells from camp at 23:00 ("out at night": a walk home that failed, or never
//! began). Then deaths by cause. usage: pos_error new:MODE:SEED DAYS
use fv_mind_lab::wild::bridge::{cell, CELL, ORIGIN};
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec};
use fv_mind_lab::wild::world::{Cause, DAY_S, TICK};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (m, seed) = a[1].strip_prefix("new:").unwrap().rsplit_once(':').unwrap();
    let days: u64 = a[2].parse().unwrap();
    let mut s = Sim::build(&Spec::new(&expand_mode(m), seed.parse().unwrap(), days as u32));
    // (Where the body is, in its own map's felt seconds.)
    let truth = |s: &Sim, i: usize| -> (i64, i64) {
        let b = &s.w.bodies[i];
        let hut = s.w.huts[b.village as usize].0;
        let o = (s.w.places[hut].x, s.w.places[hut].y);
        (ORIGIN * CELL + (b.x - o.0) as i64 * 1000 / b.pace as i64, ORIGIN * CELL + (b.y - o.1) as i64 * 1000 / b.pace as i64)
    };
    let n0 = s.w.bodies.len();
    let mut prev: Vec<Option<(i64, i64)>> = vec![None; n0];
    let (mut errs, mut jumps, mut home_wrong, mut out) = (Vec::<i64>::new(), 0u32, 0u32, 0u32);
    let mut tot = (0u64, 0u64, 0u64);
    let ticks = days * (DAY_S / TICK);
    let o0 = ORIGIN as i32;
    for _ in 0..ticks {
        let o: Vec<usize> = (0..s.folk.len()).collect();
        s.step(1, &o);
        let tod = s.w.t % DAY_S;
        let hourly = tod % 3600 < TICK;
        let night = tod >= 22 * 3600 || tod < 5 * 3600;
        let n = s.w.bodies.len().min(s.folk.len());
        if prev.len() < n { prev.resize(n, None); }
        for i in 0..n {
            let b = &s.w.bodies[i];
            if !b.alive || b.wanderer { prev[i] = None; continue; }
            let me = s.folk[i].mental.me;
            let t = truth(&s, i);
            let e = (me.0 - t.0, me.1 - t.1);
            // (A jump: in one tick my belief moves 2 cells or more against my body.)
            if let Some(p) = prev[i] { if (e.0 - p.0).abs().max((e.1 - p.1).abs()) >= 2 * CELL { jumps += 1; } }
            prev[i] = Some(e);
            if hourly { errs.push(e.0.abs().max(e.1.abs())); }
            let (me, t) = ((cell(me.0), cell(me.1)), (cell(t.0), cell(t.1)));
            if tod >= 23 * 3600 && tod < 23 * 3600 + TICK && (t.0 - o0).abs().max((t.1 - o0).abs()) > 2 { out += 1; }
            if hourly && night && me.0 == o0 && me.1 == o0 && (t.0 - o0).abs().max((t.1 - o0).abs()) > 1 { home_wrong += 1; }
        }
        if tod < TICK {
            errs.sort();
            let q = |f: usize| errs.get(errs.len() * f / 10).copied().unwrap_or(0) as f64 / CELL as f64;
            tot.0 += jumps as u64; tot.1 += home_wrong as u64; tot.2 += out as u64;
            println!("day {} err_median {:.2} err_p90 {:.2} jumps2 {} home_wrong_h {} out_night {}", s.w.day(), q(5), q(9), jumps, home_wrong, out);
            errs.clear(); jumps = 0; home_wrong = 0; out = 0;
        }
    }
    let mut by: std::collections::BTreeMap<&str, u32> = Default::default();
    for d in s.w.ext3.deaths.iter() {
        let c = Cause::ALL.get(d.cause as usize).map_or("?", |c| c.name());
        *by.entry(c).or_default() += 1;
        println!("death day {} slot {} {} age_d {}", d.day, d.slot, c, d.age);
    }
    println!("total jumps2 {} home_wrong_h {} out_night {} deaths {:?}", tot.0, tot.1, tot.2, by);
    println!("end day {} hash={:#018x}", s.w.day(), s.state_hash());
}
