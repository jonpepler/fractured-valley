//! pos_error: how wrong each person is about where they are (a measure: reads only).
//! Each day: the error between where a mind believes it is (`Mental::me`) and where its body is, in
//! cells of its own map (the larger axis, unrounded), as the median and worst tenth over the living, sampled
//! hourly; jumps of 2 cells or more in one tick; and person-hours at night (22:00-05:00) believing
//! I am at my camp's cell when I am more than a cell from it ("thought I was home"); and people
//! more than two cells from camp at 23:00 ("out at night": a walk home that failed, or never
//! began). Then deaths by cause. With `pilotweigh`, how honest each mind's own spread is
//! (`MentalExt19::me`): by spread, how often the true error on an axis is within one spread and two
//! (about 68 % and 95 % if honest), and, of the hours a mind says it is within a cell (two spreads
//! at most a cell), how often it is. Walks home: a walk that sets out for the hut or hearth fails
//! if the body is not within a cell of the hut three times the plain walking time later.
//! Stalls: a walk under way whose body gets under a quarter patch a tick, an hour running, and
//! ends the hour within a patch of where it began, by age
//! (child under 12, adult); and of thirst deaths, how many had one in their last two days. usage: pos_error new:MODE:SEED DAYS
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
    // (By spread in quarter cells: 0-1, 1-2, 2-4, 4-8, 8+: samples, axes within one spread, within two.)
    let mut cal = [[0u64; 3]; 5];
    let mut claim = (0u64, 0u64);
    // (Walks home: open walk per slot (deadline tick), and counts set out / failed.)
    let mut home: Vec<Option<u64>> = vec![None; n0];
    let mut walks = (0u64, 0u64);
    // (Stalls: per slot, ticks running, the tick its position was taken, and the last stall's tick.)
    // (Per slot: ticks walking running, position last tick, last stall's time, where the run began.)
    let mut srun: Vec<(u32, (i32, i32), u64, (i32, i32))> = vec![(0, (0, 0), 0, (0, 0)); n0];
    let (mut st_child, mut st_adult, mut thirst_n, mut thirst_st) = (0u64, 0u64, 0u64, 0u64);
    let (mut st_held, mut shown) = (0u64, 0u32);
    let mut was_alive: Vec<bool> = vec![false; n0];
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
        if home.len() < n { home.resize(n, None); }
        if srun.len() < n { srun.resize(n, (0, (0, 0), 0, (0, 0))); was_alive.resize(n, false); }
        for i in 0..n {
            let b = &s.w.bodies[i];
            if was_alive[i] && !b.alive {
                if matches!(b.died, Some((_, Cause::Thirst))) { thirst_n += 1; if srun[i].2 > 0 && s.w.t <= srun[i].2 + 2 * DAY_S { thirst_st += 1; } }
                srun[i] = (0, (0, 0), 0, (0, 0));
            }
            was_alive[i] = b.alive;
            if !b.alive { continue; }
            let going = matches!(b.act, fv_mind_lab::wild::sense::Act::Walk { secs, .. } if secs > 0) || matches!(b.act, fv_mind_lab::wild::sense::Act::WalkTo(_));
            let (px, py) = srun[i].1;
            let got = (((b.x - px) as f64).hypot((b.y - py) as f64)) as i64;
            srun[i].1 = (b.x, b.y);
            // (A stall: walking an hour running, each tick under a quarter patch, and ending the hour
            // within a patch of where it began. A slow walker going steadily one way isn't one.)
            if going && got < fv_mind_lab::wild::terrain::PATCH as i64 / 4 && !b.asleep { if srun[i].0 == 0 { srun[i].3 = (px, py); } srun[i].0 += 1; } else { srun[i].0 = 0; }
            let net = (((b.x - srun[i].3.0) as f64).hypot((b.y - srun[i].3.1) as f64)) as i64;
            if srun[i].0 == (3600 / TICK) as u32 && net >= fv_mind_lab::wild::terrain::PATCH as i64 { srun[i].0 = 0; }
            if srun[i].0 == (3600 / TICK) as u32 {
                // (A child in arms moves only with its carer: not its own walk, not counted.)
                let c = s.w.ext3.carer.get(i).copied().unwrap_or(fv_mind_lab::wild::world::NOBODY);
                let cd = if c != fv_mind_lab::wild::world::NOBODY && s.w.bodies[c as usize].alive { (((s.w.bodies[c as usize].x - b.x) as f64).hypot((s.w.bodies[c as usize].y - b.y) as f64)) as i64 } else { -1 };
                let held = s.w.carried(i) && cd >= 0 && cd <= 20;
                if !s.w.adult(i) && shown < 3 { shown += 1; println!("child stall day {} slot {i} age_d {} carried-age {} carer {} carer_m {cd} act {:?}", s.w.t / DAY_S, s.w.age(i), s.w.carried(i), c, b.act); }
                if held { st_held += 1; } else if s.w.adult(i) { st_adult += 1; } else { st_child += 1; }
                srun[i].2 = s.w.t;
            }
        }
        for i in 0..n {
            let b = &s.w.bodies[i];
            if !b.alive || b.wanderer { prev[i] = None; home[i] = None; continue; }
            {
                let (hut, hearth) = s.w.huts[b.village as usize];
                let hp = &s.w.places[hut];
                let dm = (((hp.x - b.x) as f64).hypot((hp.y - b.y) as f64)) as i64;
                let near = dm * 1000 / b.pace as i64 <= CELL;
                if let Some(dl) = home[i] {
                    if near { home[i] = None; } else if s.w.t > dl { walks.1 += 1; home[i] = None; }
                } else if let fv_mind_lab::wild::sense::Act::WalkTo(h) = b.act {
                    if !near && (h == s.w.handle_of_place(hut) || h == s.w.handle_of_place(hearth)) {
                        walks.0 += 1;
                        home[i] = Some(s.w.t + 3 * (dm * 1000 / b.pace as i64).max(TICK as i64) as u64);
                    }
                }
            }
            let me = s.folk[i].mental.me;
            let t = truth(&s, i);
            let e = (me.0 - t.0, me.1 - t.1);
            // (A jump: in one tick my belief moves 2 cells or more against my body.)
            if let Some(p) = prev[i] { if (e.0 - p.0).abs().max((e.1 - p.1).abs()) >= 2 * CELL { jumps += 1; } }
            prev[i] = Some(e);
            if hourly { errs.push(e.0.abs().max(e.1.abs())); }
            let sp = s.folk[i].ext19.me as i64;
            if hourly && sp > 0 {
                let q = sp * 4 / CELL;
                let bin = match q { 0 => 0, 1 => 1, 2..=3 => 2, 4..=7 => 3, _ => 4 };
                cal[bin][0] += 2;
                for a in [e.0.abs(), e.1.abs()] { if a <= sp { cal[bin][1] += 1; } if a <= 2 * sp { cal[bin][2] += 1; } }
                if 2 * sp <= CELL { claim.0 += 1; if e.0.abs().max(e.1.abs()) <= CELL { claim.1 += 1; } }
            }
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
    println!("stalls over an hour: children {st_child} adults {st_adult} (children in arms, not counted, {st_held}); thirst deaths {thirst_n}, with a stall in their last two days {thirst_st}");
    println!("total jumps2 {} home_wrong_h {} out_night {} births {} walks_home {} failed {} deaths {:?}", tot.0, tot.1, tot.2, s.w.ext3.births.len(), walks.0, walks.1, by);
    if claim.0 > 0 || cal.iter().any(|c| c[0] > 0) {
        for (k, nm) in ["<0.25", "0.25-0.5", "0.5-1", "1-2", ">=2"].iter().enumerate() {
            let c = cal[k];
            if c[0] > 0 { println!("spread {nm} cells: axis-samples {} within 1 spread {}% within 2 {}%", c[0], c[1] * 100 / c[0], c[2] * 100 / c[0]); }
        }
        println!("says within a cell: {} hours, is within a cell {}%", claim.0, if claim.0 > 0 { claim.1 * 100 / claim.0 } else { 0 });
    }
    println!("end day {} hash={:#018x}", s.w.day(), s.state_hash());
}
