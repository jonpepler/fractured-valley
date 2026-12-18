//! Habits S3: listening (12.7), felt units (12.9), passive rhythms (12.8) and habits grown in
//! sleep, in stage 5's village (round 3's `once` and `sight`), many valleys, each mode.
//! `cargo run --release --example habits_s3 -- <seeds> <people> <days> <modes> [tag]`
//! e.g. modes `s5+once+sight,s5+once+sight+hb2,s5+once+sight+rh,s5+once+sight+rh+grow`.
//! Writes `out/habits/s3-{runs,habits,tod,chains,minds}<tag>.csv` and, when habits grew, the
//! gallery `out/habits/s3-gallery<tag>.html` (a sample of grown habits, each with its card).
//! `FV_SEED_FROM` starts at another seed; `FV_THREADS` sets how many runs at once.
//!
//! Everything here reads the world and the minds from outside, after the fact; no mind reads it.
use fv_mind_lab::habits::{card, lang};
use fv_mind_lab::people::chains::{binom_tail, NEED_NAMES, NEEDS};
use fv_mind_lab::people::grow::{self, Grow};
use fv_mind_lab::village::runs::{layout, place_class, run_with, stats, Setup, PLACE_NAMES};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// One grown habit kept for the gallery: its description, its numbers, and where it came from.
struct Sample { key: (u64, usize, String), desc: lang::Desc, live: card::Live, need: usize, tod: usize, class: usize, ok: i32 }

/// (Review H1/M4) for a food habit: the share of its part of the day's ticks in which its place's
/// bush is ripening, and the same averaged over the other bushes the mind knows (−1: none).
fn ripe_shares(v: &fv_mind_lab::people::sim::Valley, p: &fv_mind_lab::people::person::Person, target: usize, tod: usize) -> (f64, f64) {
    use fv_mind_lab::people::{api, world::{Kind, PLACE_RADIUS}};
    let Some(r) = v.w.rhythms.as_ref() else { return (-1.0, -1.0) };
    let ticks: Vec<u32> = (0..fv_mind_lab::people::scenarios::DAY).filter(|&t| api::tod_of(api::light_at(t)) == tod).collect();
    if ticks.is_empty() { return (-1.0, -1.0); }
    let bush_at = |pi: usize| -> Option<u32> { if !p.m.place_learnt(pi) { return None; } let (x, y) = p.m.place_xy(pi); v.w.things.iter().filter(|t| t.kind == Kind::Berry && fv_mind_lab::people::world::d2(t.x, t.y, x, y) <= PLACE_RADIUS * PLACE_RADIUS).min_by_key(|t| (fv_mind_lab::people::world::d2(t.x, t.y, x, y), t.id)).map(|t| t.id) };
    let share = |id: u32| ticks.iter().filter(|&&t| r.ripening(id, t)).count() as f64 / ticks.len() as f64;
    let Some(tb) = bush_at(target) else { return (-1.0, -1.0) };
    let held = |pi: usize| p.m.expect[pi].get(fv_mind_lab::mind::key(Kind::Berry.k(), false)).copied().unwrap_or(0) as i32 >= fv_mind_lab::mind::IGNORE_BELOW;
    let mut others: Vec<u32> = (0..p.m.place_nodes.len()).filter(|&pi| pi != target && held(pi)).filter_map(bush_at).filter(|&b| b != tb).collect();
    others.sort_unstable(); others.dedup();
    (share(tb), if others.is_empty() { -1.0 } else { others.iter().map(|&b| share(b)).sum::<f64>() / others.len() as f64 })
}

/// Stage C (12.10): what a grown habit's person believes (with its own place name) and whether it
/// is true by world truth, which no mind reads: (belief, truth words, 1 true / 0 false / −1 not judged).
fn belief(v: &fv_mind_lab::people::sim::Valley, p: &fv_mind_lab::people::person::Person, need: usize, tod: usize, place: usize, occ: &[Vec<u32>], occ_self: &[Vec<Vec<u32>>], occ_n: &[u64], fruit: &std::collections::BTreeMap<(u32, usize), u64>) -> (String, String, i32) {
    use fv_mind_lab::people::{rhythms, world::{d2, Kind, PLACE_RADIUS}};
    // (Stage D, 12.15: the place in the person's own words.)
    let b = p.belief_words(need, tod, place);
    if !p.m.place_learnt(place) { return (b, "a place it has forgotten".into(), -1); }
    let (x, y) = p.m.place_xy(place);
    let near = |k: Kind, r: i32| v.w.things.iter().any(|t| t.alive && t.kind == k && d2(t.x, t.y, x, y) <= r * r);
    let (ok, why) = match need {
        0 => {
            // (Review C, L2: the nearest bush, as `ripe_shares` takes it.)
            let bush = v.w.things.iter().filter(|t| t.kind == Kind::Berry && d2(t.x, t.y, x, y) <= PLACE_RADIUS * PLACE_RADIUS).min_by_key(|t| (d2(t.x, t.y, x, y), t.id)).map(|t| t.id);
            // (Judged by fruit actually there at that time of day over the run, not by the ripening window.)
            match bush {
                None => (false, "false: there is no bush there".to_string()),
                Some(id) => { let sh = fruit.get(&(id, tod)).copied().unwrap_or(0) * 100 / occ_n[tod].max(1);
                    if sh >= 10 { (true, format!("true: its bush has fruit {sh}% of that time")) } else { (false, format!("false: its bush has fruit {sh}% of that time")) } }
            }
        }
        1 | 5 => if near(Kind::Water, PLACE_RADIUS) { (true, "true: there is water there".into()) } else { (false, "false: there is no water there".into()) },
        2 => return (b, "not judged: a body sleeps wherever night finds it".into(), -1),
        3 => if near(Kind::Hut, rhythms::SHELTER_R + 2) { (true, "true: the hut shelters it".into()) } else { (false, "false: nothing there warms anyone; the sun, or nothing, did".into()) },
        _ => {
            let (w, _) = v.w.size;
            let c = occ_n[tod].max(1) as f64;
            // (Review C, L1: others only, not the person itself.)
            let mut sum = 0u64; for dx in -3..=3 { for dy in -3..=3 { let (xx, yy) = (x + dx, y + dy); if xx >= 0 && yy >= 0 && xx < w && yy < v.w.size.1 { let c = (yy * w + xx) as usize; sum += (occ[tod][c] - occ_self[p.i][tod][c]) as u64; } } }
            let m = sum as f64 / c;
            if m >= 0.5 { (true, format!("true: about {m:.1} people are near it then")) } else { (false, format!("false: about {m:.1} people are near it then")) }
        }
    };
    (b, why, ok as i32)
}

/// The part-of-day null model for one mind and need (measures only: binomial, f64).
fn tod_row(g: &Grow, d: usize) -> String {
    // Need alone (S2's null): the best place by good outcomes with the need active.
    let best = g.out.iter().filter(|(k, _)| k.0 as usize == d).max_by_key(|(k, v)| (**v, std::cmp::Reverse(k.1))).map(|(k, v)| (k.1, *v));
    let (dg, dgall, dshare, dp) = match best {
        Some((t, good)) => { let gall = g.out_any.get(&(d as u8, t)).copied().unwrap_or(0).max(good); let share = g.dn[d] as f64 / g.all.max(1) as f64; (good, gall, share, binom_tail(gall, good, share.min(1.0))) }
        None => (0, 0, 0.0, 1.0),
    };
    // Need and part of day: each part's best place, against the need-conditional null.
    let (mut ctxs, mut sig, mut sig_int, mut sig_both) = (0, 0, 0, 0);
    let mut bestk: (f64, usize, u32, u32, f64) = (1.0, 0, 0, 0, 0.0);
    for k in 0..6u8 {
        let Some(&n_ctx) = g.ctx.get(&(d as u8, k)) else { continue };
        let Some((t, _, good, _)) = g.best(d as u8, k) else { continue };
        ctxs += 1;
        let gall = g.out.get(&(d as u8, t)).copied().unwrap_or(0).max(good);
        let share = n_ctx as f64 / g.dn[d].max(1) as f64;
        let p = binom_tail(gall, good, share.min(1.0));
        if good >= grow::MIN_GOOD && p < 0.05 { sig += 1; }
        if grow::significant(good, gall, n_ctx, g.dn[d]).is_some() { sig_int += 1; if grow::place_matters(good, g.hit[&(d as u8, k, t)].0, grow::ctx_good(g, d as u8, k), n_ctx) { sig_both += 1; } }
        if good > 0 && p < bestk.0 { bestk = (p, k as usize, good, gall, share); }
    }
    format!("{},{},{},{dg},{dgall},{dshare:.4},{dp:.5},{ctxs},{sig},{sig_int},{sig_both},{},{},{},{:.4},{:.5}", NEED_NAMES[d], g.dn[d], g.all, fv_mind_lab::habits::lang::TOD_WORDS[bestk.1], bestk.2, bestk.3, bestk.4, bestk.0)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seeds: usize = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(8);
    let n: usize = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(20);
    let days: u32 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(30);
    let modes: Vec<String> = a.get(4).map(|m| m.split(',').map(String::from).collect()).unwrap_or(vec!["s5+once+sight+rh".into(), "s5+once+sight+rh+grow".into()]);
    let tag = a.get(5).cloned().unwrap_or_default();
    std::fs::create_dir_all("out/habits").unwrap();
    let f = |name: &str| Mutex::new(std::fs::File::create(format!("out/habits/s3-{name}{tag}.csv")).unwrap());
    let (runs, habitsf, todf, chainsf, mindsf, peoplef, hopsf) = (f("runs"), f("habits"), f("tod"), f("chains"), f("minds"), f("people"), f("hops"));
    writeln!(hopsf.lock().unwrap(), "seed,mode,habit_pushed,hops,thinks,reads,settled_at").unwrap();
    writeln!(peoplef.lock().unwrap(), "seed,mode,person,thinks,visits,at_camp,ticks,nap_ticks,fire0,fire,smell0,smell,nap0,nap,others_min,cold_rate,lonely_rate,dirt_rate,skip_thinks,skips,skip_surprised,margin0,margin,clock0,clock,clock_nap_ticks,others_odd,others_warmth,dist_flags,dist_checks,seen_averse,seen_tolerant,ev_fire,ev_missed,ev_smell,ev_kept,ev_broken").unwrap();
    writeln!(runs.lock().unwrap(), "seed,mode,n,days,hash,run_s,thinks,meals,drinks,gossip,help,proposals,caught,gored,surprised,said,heard_per_tick,trust,warmth,bytes_per_person,places,danger_ticks,slept_at_camp,\
think_reads,question_reads,fire_fuel,tell_fuel,night_fuel,grow_units,chain_units,consol_units,comparable,questions,by_habit,habits_hand,habits_grown,grown_dormant,stood,stood_cut,told,cold_mean,lonely_mean,dirty_mean,habit_b,chain_b,grow_b,evening_awake,evening_at_hut,dirty_at_water,smelt,met_at_fire,missed,close_kept,close_broken,talk_kept,talk_broken,null_kept,null_broken,news_flag_n,news_flag_dw,news_null_n,news_null_dw,\
glance_due,glance_held,held_error,held_pain,held_creature,held_need,held_need_only,glance_passed,ratio_lt1250,ratio_1250,ratio_1619,ratio_2000,ratio_4000,ratio_alone,ratio_none,\
flags_real,flags_shuf,yf_n,yf_dw,yf_dt,yf_dodd,yf_gossip,yf_came,yf_days,yn_n,yn_dw,yn_dt,yn_dodd,yn_gossip,yn_came,yn_days").unwrap();
    writeln!(habitsf.lock().unwrap(), "seed,mode,person,reactivity,habit,grown,need,tod,target,target_class,ripe_target,ripe_others,born,good,n,strength,dormant,fired,pushed,pushed_away,followed_away,kept,broken,lapsed,told,observe_fuel,ask_fuel,stood,stood_cut,true_belief,belief,truth").unwrap();
    writeln!(todf.lock().unwrap(), "seed,mode,person,need,need_choices,choices,need_good,need_good_all,need_share,need_p,tod_contexts,tod_sig,tod_sig_int,tod_sig_place,best_tod,best_good,best_good_all,best_share,best_p").unwrap();
    writeln!(chainsf.lock().unwrap(), "{}", fv_mind_lab::people::chains::CHAINS_HEADER).unwrap();
    writeln!(mindsf.lock().unwrap(), "{}", fv_mind_lab::people::chains::MINDS_HEADER).unwrap();
    let from: u64 = std::env::var("FV_SEED_FROM").ok().and_then(|x| x.parse().ok()).unwrap_or(1);
    let jobs: Vec<(u64, String)> = (from..from + seeds as u64).flat_map(|s| modes.iter().map(move |m| (s, m.clone()))).collect();
    let next = AtomicUsize::new(0);
    let threads = std::env::var("FV_THREADS").ok().and_then(|x| x.parse().ok()).unwrap_or_else(|| std::thread::available_parallelism().map(|x| x.get()).unwrap_or(4));
    let samples: Mutex<Vec<Sample>> = Mutex::new(vec![]);
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| loop {
                // (Review D, H1) when each think's leading place settled: a measure, on request.
                fv_mind_lab::think::LEAD_PROBE.with(|c| c.set(std::env::var("FV_LEAD_PROBE").is_ok()));
                let k = next.fetch_add(1, Ordering::Relaxed);
                let Some((seed, mode)) = jobs.get(k).cloned() else { break };
                let mut s = Setup::new(seed, n, days);
                s.apply_mode(&mode);
                let lay = layout(seed);
                let t_run = std::time::Instant::now();
                let mut rh = [0u64; 4];
                // (Stage C) gathering and washing: awake person-ticks in the evening or after dark,
                // and of them by the hut; person-ticks within a cell of water while dirty (≥ 100);
                // and where people are by part of the day (for judging lonely habits).
                let mut gw = [0u64; 3];
                let (gw_x, gw_y) = (fv_mind_lab::people::world::GRID_W, fv_mind_lab::people::world::GRID_H);
                let mut occ: Vec<Vec<u32>> = vec![vec![0; (gw_x * gw_y) as usize]; 6];
                let mut occ_n = vec![0u64; 6];
                let mut occ_self: Vec<Vec<Vec<u32>>> = vec![vec![vec![0; (gw_x * gw_y) as usize]; 6]; n];
                let mut fruit: std::collections::BTreeMap<(u32, usize), u64> = Default::default();
                let mut naps = vec![0u32; n];
                // (Stage E, 12.22) warmth of each person for each other, by night; and for each
                // "kept at a distance" raised, and each check that wasn't, the other's warmth for
                // me now against five nights before (news, against a null).
                let mut wh: Vec<Vec<i32>> = vec![];
                let mut news = [(0i64, 0u64); 2];
                // (Review E, M4) by night (the mind's night count): each person's warmth, trust and
                // model oddness (per mille) for each other; and bad gossip by speaker about whom.
                let mut by_night: std::collections::BTreeMap<u32, (Vec<i32>, Vec<i32>, Vec<i32>, Vec<u32>)> = Default::default();
                let mut gossip_bad: Vec<u32> = vec![0; n * n];
                let (rec, v) = run_with(&s, 1, None, &mut |v, night| {
                    if v.folk.iter().any(|p| p.s5().is_some_and(|x| x.distance.is_some())) {
                        let nn = v.folk.len();
                        for u in &v.w.air { if let fv_mind_lab::people::talk::Say::Gossip { about, good: false } = u.say { if (about as usize) < nn && u.speaker < nn { gossip_bad[u.speaker * nn + about as usize] += 1; } } }
                        if night {
                            let at = |f: &dyn Fn(&fv_mind_lab::people::person::Person, usize) -> i32| -> Vec<i32> { (0..nn * nn).map(|k| { let (a, b) = (k / nn, k % nn); if a == b { 0 } else { f(&v.folk[a], b) } }).collect() };
                            by_night.insert(v.folk[0].m.nights, (at(&|p, b| p.warmth(b)), at(&|p, b| p.trust(b)), at(&|p, b| p.s5().map_or(0, |x| x.models[b].odd)), gossip_bad.clone()));
                        }
                    }
                    if night && v.folk.iter().any(|p| p.s5().is_some_and(|x| x.distance.is_some())) {
                        let nn = v.folk.len();
                        let m: Vec<i32> = (0..nn * nn).map(|k| { let (a, b) = (k / nn, k % nn); if a == b { 0 } else { v.folk[a].warmth(b) } }).collect();
                        if wh.len() >= 5 {
                            let old = &wh[wh.len() - 5];
                            for p in &v.folk { if let Some(d) = p.s5().and_then(|x| x.distance.as_ref()) {
                                for j in 0..d.days.len() {
                                    if j == p.i || d.days[j] < fv_mind_lab::people::stagee::DIST_DAYS || d.slow[j] < fv_mind_lab::people::stagee::USED_TO { continue; }
                                    let f = d.flagged_tonight.contains(&(j as u16)) as usize;
                                    news[f].0 += (m[j * nn + p.i] - old[j * nn + p.i]) as i64; news[f].1 += 1;
                                }
                            } }
                        }
                        wh.push(m);
                    }
                    if let Some(r) = v.w.rhythms.as_ref() {
                        use fv_mind_lab::people::world::{d2, Kind};
                        let tod = fv_mind_lab::people::api::tod_of(v.w.light());
                        occ_n[tod] += 1;
                        if let Some(vs) = v.w.village.as_ref() { for b in &vs.bushes { if b.servings > 0 { *fruit.entry((b.id, tod)).or_insert(0) += 1; } } }
                        let huts: Vec<(i32, i32)> = v.w.things.iter().filter(|t| t.alive && t.kind == Kind::Hut).map(|t| (t.x, t.y)).collect();
                        let waters: Vec<(i32, i32)> = v.w.things.iter().filter(|t| t.alive && t.kind == Kind::Water).map(|t| (t.x, t.y)).collect();
                        for i in 0..v.w.people.len() {
                            let q = &v.w.people[i];
                            if v.w.dozing.get(i).copied().unwrap_or(false) && tod != fv_mind_lab::people::api::EVENING && tod != fv_mind_lab::people::api::NIGHT_TOD { naps[i] += 1; }
                            if q.asleep || q.away { continue; }
                            if q.x >= 0 && q.y >= 0 && q.x < gw_x && q.y < gw_y { occ[tod][(q.y * gw_x + q.x) as usize] += 1; occ_self[i][tod][(q.y * gw_x + q.x) as usize] += 1; }
                            let b = r.body(i); rh[0] += 1; rh[1] += b[0] as u64; rh[2] += b[1] as u64; rh[3] += b[2] as u64;
                            if tod == fv_mind_lab::people::api::EVENING || tod == fv_mind_lab::people::api::NIGHT_TOD { gw[0] += 1; if huts.iter().any(|&(x, y)| d2(x, y, q.x, q.y) <= fv_mind_lab::people::rhythms::FIRE_R * fv_mind_lab::people::rhythms::FIRE_R) { gw[1] += 1; } }
                            if b[2] >= 100 && waters.iter().any(|&(x, y)| (x - q.x).abs().max((y - q.y).abs()) <= 1) { gw[2] += 1; }
                        }
                    }
                });
                let run_s = t_run.elapsed().as_secs_f64();
                // (Review E, M4) "less than they used to" against yardsticks, flagged against unflagged
                // checks; and against the same days in a shuffled order (a null for the flag rate).
                // ys: [n, warmth change, trust change, oddness change, bad gossip, came in the next 5 days seen, days].
                let mut ys = [[0i64; 7]; 2];
                let (mut flags_real, mut flags_shuf) = (0u64, 0u64);
                for p in &v.folk { if let Some(d) = p.s5().and_then(|x| x.distance.as_ref()) {
                    for (j, lg) in d.log.iter().enumerate() {
                        if j == p.i || lg.is_empty() { continue; }
                        let seq: Vec<bool> = lg.iter().map(|x| x.1).collect();
                        let rp = fv_mind_lab::people::stagee::replay(&seq);
                        flags_real += rp.iter().filter(|x| x.1).count() as u64;
                        let mut sh = seq.clone();
                        for k in (1..sh.len()).rev() { let r = (fv_mind_lab::rng::hash(seed, (p.i * n + j) as u64, k as u64, 0x5f1) % (k as u64 + 1)) as usize; sh.swap(k, r); }
                        flags_shuf += fv_mind_lab::people::stagee::replay(&sh).iter().filter(|x| x.1).count() as u64;
                        for (k, &(chk, raised)) in rp.iter().enumerate() {
                            if !chk { continue; }
                            let night = lg[k].0 as u32;
                            let (Some(now), Some(old)) = (by_night.get(&night), by_night.get(&night.saturating_sub(5))) else { continue };
                            let f = raised as usize;
                            let ji = j * n + p.i;
                            let y = &mut ys[f];
                            y[0] += 1; y[1] += (now.0[ji] - old.0[ji]) as i64; y[2] += (now.1[ji] - old.1[ji]) as i64; y[3] += (now.2[ji] - old.2[ji]) as i64; y[4] += (now.3[ji] - old.3[ji]) as i64;
                            let next: Vec<bool> = lg[k + 1..].iter().take(5).map(|x| x.1).collect();
                            y[5] += next.iter().filter(|&&c| c).count() as i64; y[6] += next.len() as i64;
                        }
                    }
                } }
                let st = stats(&v);
                let (mut trust1, mut warm1) = (0i64, 0i64);
                for p in &v.folk { for j in 0..n { if j == p.i { continue; } trust1 += p.trust(j) as i64; warm1 += p.warmth(j) as i64; } }
                let pairs = (n * (n - 1)) as f64;
                let last = rec.after.last().unwrap();
                let mean = |f: &dyn Fn(&fv_mind_lab::village::runs::Storage) -> usize| last.iter().map(f).sum::<usize>() as f64 / n as f64;
                let tot = |f: &dyn Fn(&fv_mind_lab::village::life::Stats) -> u32| st.iter().map(f).sum::<u32>();
                let sum_day = |f: &dyn Fn(&fv_mind_lab::village::runs::DayRec) -> u32| rec.day.iter().map(f).sum::<u32>();
                let s5s: Vec<&fv_mind_lab::people::stage5::Stage5> = v.folk.iter().filter_map(|p| p.s5()).collect();
                let jd = |f: &dyn Fn(&fv_mind_lab::people::judged::Judged) -> u32| s5s.iter().filter_map(|x| x.judged.as_ref()).map(|j| f(j)).sum::<u32>();
                let ss = |f: &dyn Fn(&fv_mind_lab::people::stage5::S5Stats) -> u64| s5s.iter().map(|x| f(&x.stats)).sum::<u64>();
                let slept: usize = rec.slept.iter().map(|x| x.iter().filter(|&&c| c == 0).count()).sum();
                let slept_n: usize = rec.slept.iter().map(|x| x.len()).sum();
                let hs = |f: &dyn Fn(&fv_mind_lab::people::bighabit::HStat) -> u64| s5s.iter().filter_map(|x| x.big.as_ref()).map(|b| b.stats.iter().map(f).sum::<u64>()).sum::<u64>();
                let (fire, tell, night) = (hs(&|h| h.ask_fuel), hs(&|h| h.observe_fuel), hs(&|h| h.forget_fuel));
                let grow_u: u64 = s5s.iter().filter_map(|x| x.chains.as_ref().and_then(|c| c.grow.as_ref())).map(|g| g.units).sum();
                let chain_u: u64 = s5s.iter().filter_map(|x| x.chains.as_ref()).map(|c| c.stats.units).sum();
                let consol: i64 = v.folk.iter().map(|p| p.m.consol.total_units).sum();
                let qreads = ss(&|x| x.think_visits);
                let comparable = rec.visits + qreads + fire + tell + night + grow_u + chain_u;
                let (mut hand, mut grown, mut gdorm) = (0usize, 0usize, 0usize);
                let mut hl = String::new();
                for p in &v.folk {
                    let Some(b) = p.s5().and_then(|s| s.big.as_ref()) else { continue };
                    for h in 0..b.habits.len() {
                        let o = b.origin[h];
                        let dormant = p.hb_dormant(h);
                        if o.grown { grown += 1; if dormant { gdorm += 1; } } else { hand += 1; }
                        let x = b.stats[h];
                        // (Review C, L2: everything judged on the place it holds now: its memory, else where it grew.)
                        let held = b.habits[h].table(0).and_then(|t| t.cells.first()).map(|c| c[0]).filter(|&x| x >= 0).unwrap_or(o.target);
                        let class = if o.grown { usize::try_from(held).ok().filter(|&t| t < p.m.place_nodes.len() && p.m.place_learnt(t)).map_or(7, |t| { let (px, py) = p.m.place_xy(t); place_class(&v.w, &lay, px, py) }) } else { 99 };
                        let strength = p.hb_strength(h);
                        let (rt, ro) = if o.grown && o.drive == 0 && held >= 0 && (held as usize) < p.m.place_nodes.len() { ripe_shares(&v, p, held as usize, o.tod as usize) } else { (-1.0, -1.0) };
                        let (bel, truth, ok) = if o.grown && held >= 0 && (held as usize) < p.m.place_nodes.len() { belief(&v, p, o.drive as usize, o.tod as usize, held as usize, &occ, &occ_self, &occ_n, &fruit) } else { (String::new(), String::new(), -1) };
                        hl.push_str(&format!("{seed},{mode},{},{},{},{},{},{},{},{},{rt:.3},{ro:.3},{},{},{},{strength},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n", p.i, p.m.temperament.reactivity, b.habits[h].desc.name, o.grown as u8, if o.grown { NEED_NAMES[o.drive as usize] } else { "-" }, if o.grown { lang::TOD_WORDS[o.tod as usize] } else { "-" }, o.target,
                            if class == 99 { "-" } else { PLACE_NAMES[class] }, o.night, o.good, o.n, dormant as u8, x.fired, x.pushed, x.pushed_away, x.followed_away, x.kept, x.broken, x.lapsed, x.told, x.observe_fuel, x.ask_fuel, x.stood, x.stood_cut, ok, bel.replace(',', ";"), truth.replace(',', ";")));
                        // The gallery: grown habits from the first seeds of the first grow mode.
                        if o.grown && seed < from + 6 && mode.contains("grow") && !mode.contains("nopush") && !mode.contains("grownull") {
                            let live = card::Live { strengths: vec![strength], fired: x.fired, pushed: x.pushed, followed: x.followed, overridden: x.overridden, refused: x.refused, pushed_away: x.pushed_away, followed_away: x.followed_away, base_away: None,
                                kept: x.kept, broken: x.broken, lapsed: x.lapsed, fuel_per_fire: if x.fired > 0 { x.ask_fuel as f64 / x.fired as f64 } else { 0.0 }, observe_fuel: x.observe_fuel, asks: x.asks, slots: vec![], answered: x.answered, dormant: dormant as usize, revived: x.revived, belief: bel.clone(), truth: truth.clone(),
                                note: format!("Valley {seed}, person {} (reactivity {}), grown on night {} from {} good repeats in {} choices; its place is at the {} (world truth, not the mind's). Numbers at the end of {days} days.", p.i, p.m.temperament.reactivity, o.night, o.good, o.n, PLACE_NAMES[class.min(7)]) };
                            samples.lock().unwrap().push(Sample { key: (seed, p.i, b.habits[h].desc.name.clone()), desc: (*b.habits[h].desc).clone(), live, need: o.drive as usize, tod: o.tod as usize, class, ok });
                        }
                    }
                }
                habitsf.lock().unwrap().write_all(hl.as_bytes()).unwrap();
                let stood = hs(&|h| h.stood); let stood_cut = hs(&|h| h.stood_cut); let told = hs(&|h| h.told);
                let habit_b: usize = s5s.iter().map(|x| x.big.as_ref().map_or(0, |b| b.bytes())).sum();
                let chain_b: usize = s5s.iter().map(|x| x.chains.as_ref().map_or(0, |c| c.bytes())).sum();
                let grow_b: usize = s5s.iter().filter_map(|x| x.chains.as_ref().and_then(|c| c.grow.as_ref())).map(|g| g.bytes()).sum();
                let rm = |k: usize| if rh[0] > 0 { rh[k] as f64 / rh[0] as f64 } else { 0.0 };
                let line = format!("{seed},{mode},{n},{days},{:016x},{run_s:.2},{},{},{},{},{},{},{},{},{},{},{:.4},{:.1},{:.1},{:.0},{:.2},{},{:.4},{},{qreads},{fire},{tell},{night},{grow_u},{chain_u},{consol},{comparable},{},{},{hand},{grown},{gdorm},{stood},{stood_cut},{told},{:.1},{:.1},{:.1},{habit_b},{chain_b},{grow_b},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                    rec.hash, tot(&|s| s.thinks), sum_day(&|d| d.meals), sum_day(&|d| d.drinks), sum_day(&|d| d.gossip), sum_day(&|d| d.help), sum_day(&|d| d.proposals), sum_day(&|d| d.caught), sum_day(&|d| d.gored), sum_day(&|d| d.surprised), sum_day(&|d| d.said),
                    rec.heard as f64 / (rec.ticks as f64 * n as f64), trust1 as f64 / pairs, warm1 as f64 / pairs, mean(&|s| s.total()), mean(&|s| s.place_count), rec.danger.iter().sum::<u32>(), slept as f64 / slept_n.max(1) as f64,
                    rec.visits, ss(&|x| x.questions as u64), ss(&|x| x.by_habit as u64), rm(1), rm(2), rm(3), gw[0], gw[1], gw[2], s5s.iter().filter_map(|x| x.cons.as_ref()).map(|c| c.smelt).sum::<u32>(), s5s.iter().filter_map(|x| x.cons.as_ref()).map(|c| c.met_at_fire).sum::<u32>(), s5s.iter().filter_map(|x| x.cons.as_ref()).map(|c| c.missed).sum::<u32>(), jd(&|x| x.close_kept), jd(&|x| x.close_broken), jd(&|x| x.talk_kept), jd(&|x| x.talk_broken), jd(&|x| x.null_kept), jd(&|x| x.null_broken), news[1].1, news[1].0, news[0].1, news[0].0,
                    rec.glance.iter().chain(rec.glance_ratio.iter()).map(|x| x.to_string()).collect::<Vec<_>>().join(","), flags_real, flags_shuf, ys[1].iter().chain(ys[0].iter()).map(|x| x.to_string()).collect::<Vec<_>>().join(","));
                writeln!(runs.lock().unwrap(), "{line}").unwrap();
                // The part-of-day null model, and S2's patterns, from the chain record (when on).
                let ms: Vec<(usize, i32, &fv_mind_lab::people::chains::Chains)> = v.folk.iter().filter_map(|p| p.s5().and_then(|s| s.chains.as_deref()).map(|c| (p.i, p.m.temperament.reactivity, c))).collect();
                if !ms.is_empty() {
                    let mut tl = String::new();
                    for (i, _, c) in &ms { for d in 0..NEEDS { if let Some(st) = c.study.as_ref() { if st.tod_full.dn[d] > 0 { tl.push_str(&format!("{seed},{mode},{i},{}\n", tod_row(&st.tod_full, d))); } } } }
                    todf.lock().unwrap().write_all(tl.as_bytes()).unwrap();
                    let (cl, ml) = fv_mind_lab::people::chains::csv_rows(seed, &mode, &ms);
                    chainsf.lock().unwrap().write_all(cl.as_bytes()).unwrap();
                    mindsf.lock().unwrap().write_all(ml.as_bytes()).unwrap();
                }
                // (Stage D, 12.16) thinking per person.
                let pl: String = (0..n).map(|i| {
                    let sd = v.folk[i].s5().and_then(|x| x.seeds.as_deref()).cloned().unwrap_or_default();
                    let x5 = v.folk[i].s5();
                    let cl = x5.and_then(|x| x.clear.as_deref()).cloned().unwrap_or_default();
                    let ck = x5.and_then(|x| x.clock.as_deref()).cloned().unwrap_or_default();
                    let ds = x5.and_then(|x| x.distance.as_deref()).cloned().unwrap_or_default();
                    let mi = x5.and_then(|x| x.mimic.as_deref()).cloned().unwrap_or_default();
                    // How odd the others find me: the share of their checked predictions about me that broke.
                    let (mut hit, mut miss, mut wsum) = (0u64, 0u64, 0i64);
                    let mut ev = [0i64; 5];
                    for q in &v.folk { if q.i != i { if let Some(e) = q.s5().and_then(|x| x.ev_about.get(i)) { for k in 0..5 { ev[k] += e[k]; } } } }
                    for q in &v.folk { if q.i == i { continue; } wsum += q.warmth(i) as i64; if let Some(m) = q.s5().and_then(|x| x.models.get(i)) { hit += m.hits.iter().sum::<u32>() as u64; miss += m.misses.iter().sum::<u32>() as u64; } }
                    format!("{seed},{mode},{i},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.4},{:.1},{},{},{},{},{},{},{},{},{}\n", rec.pthinks[i], rec.pvisits[i], rec.at[i][0], rec.at[i].iter().sum::<u32>(), naps[i], sd.start[0], sd.fire, sd.start[1], sd.smell, sd.start[2], sd.nap, sd.others_min, sd.rates[0], sd.rates[1], sd.rates[2],
                        cl.thinks, cl.skips, cl.skip_surprised, cl.start, cl.margin, ck.start, ck.shift, ck.nap_ticks, miss as f64 / (hit + miss).max(1) as f64, wsum as f64 / (n - 1) as f64, ds.flags, ds.checks, mi.seen_averse, mi.seen_tolerant, ev[0], ev[1], ev[2], ev[3], ev[4])
                }).collect();
                peoplef.lock().unwrap().write_all(pl.as_bytes()).unwrap();
                let hl: String = (0..2).flat_map(|hp| (0..10).map(move |k| (hp, k))).filter(|&(hp, k)| rec.hops[hp][k] > 0 || rec.lead[hp][k] > 0).map(|(hp, k)| format!("{seed},{mode},{hp},{k},{},{},{}\n", rec.hops[hp][k], rec.hop_reads[hp][k], rec.lead[hp][k])).collect();
                hopsf.lock().unwrap().write_all(hl.as_bytes()).unwrap();
                eprintln!("seed {seed} {mode} done ({run_s:.1} s)");
            });
        }
    });
    // The gallery: a sample of grown habits, one per (need, part of day) where there is one, the
    // strongest of each, then some weak ones too.
    let mut ss = samples.into_inner().unwrap();
    if !ss.is_empty() {
        ss.sort_by(|a, b| a.key.cmp(&b.key));
        let total = ss.len();
        let mut picked: Vec<usize> = vec![];
        for need in 0..NEEDS { for tod in 0..6 {
            if let Some(k) = (0..ss.len()).filter(|&k| ss[k].need == need && ss[k].tod == tod).max_by_key(|&k| (ss[k].live.strengths[0], std::cmp::Reverse(k))) { picked.push(k); }
        } }
        let weak: Vec<usize> = (0..ss.len()).filter(|k| !picked.contains(k)).filter(|&k| ss[k].live.dormant > 0 || ss[k].live.strengths[0] < 200).take(3).collect();
        picked.extend(weak);
        // (Stage C, 12.10) superstitions: beliefs false by world truth; examples, strongest first.
        let mut sup: Vec<usize> = (0..ss.len()).filter(|&k| ss[k].ok == 0 && !picked.contains(&k)).collect();
        sup.sort_by_key(|&k| (std::cmp::Reverse(ss[k].live.strengths[0]), k));
        picked.extend(sup.into_iter().take(6));
        let cards: Vec<String> = picked.iter().map(|&k| {
            let x = &ss[k];
            let mut d = x.desc.clone();
            // (Names repeat between minds: the card's anchor gets the valley and person.)
            d.name = format!("{} (valley {}, person {})", d.name, x.key.0, x.key.1);
            card::card(&d, &[&d], Some(&x.live))
        }).collect();
        let mut counts = std::collections::BTreeMap::new();
        for x in &ss { *counts.entry((x.need, x.class)).or_insert(0usize) += 1; }
        let mut tbl = String::from("<table><tr><th>need</th><th>habits</th><th>where their place is (world truth)</th></tr>");
        for need in 0..NEEDS {
            let all: usize = counts.iter().filter(|(k, _)| k.0 == need).map(|(_, v)| *v).sum();
            if all == 0 { continue; }
            let parts: Vec<String> = counts.iter().filter(|(k, _)| k.0 == need).map(|(k, v)| format!("{} {}", v, PLACE_NAMES[k.1.min(7)])).collect();
            tbl.push_str(&format!("<tr><td>{}</td><td>{all}</td><td>{}</td></tr>", NEED_NAMES[need], parts.join(", ")));
        }
        tbl.push_str("</table>");
        let judged = ss.iter().filter(|x| x.ok >= 0).count();
        let falsely = ss.iter().filter(|x| x.ok == 0).count();
        let (nc_j, nc_f) = (ss.iter().filter(|x| x.ok >= 0 && x.need != 3).count(), ss.iter().filter(|x| x.ok == 0 && x.need != 3).count());
        tbl.push_str(&format!("<p><b>Outside cold, {nc_f} of {nc_j} judged beliefs are false.</b> Cold habits are almost all one superstition: the sun warms everyone at dawn, and the warmth is credited to wherever the person was.</p>"));
        tbl.push_str(&format!("<p><b>Superstitions</b> (12.10): of {judged} grown habits whose belief can be judged by world truth (which no mind reads), {falsely} ({:.0}%) believe something false. Sleep habits are not judged. Each card's first line is the person's belief, and in brackets whether it is true. The six strongest superstitions are shown after the others.</p>", if judged > 0 { falsely as f64 * 100.0 / judged as f64 } else { 0.0 }));
        for need in 0..NEEDS {
            let j = ss.iter().filter(|x| x.need == need && x.ok >= 0).count();
            if j > 0 { tbl.push_str(&format!("<p class=\"hint\">{}: {} of {} false.</p>", NEED_NAMES[need], ss.iter().filter(|x| x.need == need && x.ok == 0).count(), j)); }
        }
        let intro = format!("<p>Habits S3: habits grown in sleep from each mind's own thought chains. Each night, a mind tallies its choices by need and part of the day; a context whose best place meets the need more often than the place does at other times (above a null model) becomes a habit. Nobody wrote these: the program, the words and the card are generated.</p><p>{total} grown habits in the first {} valleys of the run; shown: the strongest for each need and part of the day, then a few weak or dormant ones. Each card's numbers are that one habit's in that one mind.</p>{tbl}", 6.min(seeds));
        std::fs::write(format!("out/habits/s3-gallery{tag}.html"), card::page("Habits S3: grown in sleep", &intro, &cards)).unwrap();
    }
}
