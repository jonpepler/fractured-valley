//! WO23: what a contest run's checkpoint says: the contest measures (`conflict::EV_*`), the
//! world's blows, wounds and killings, deaths by cause (adults apart), and each village's norms
//! about fighting (the mean of its living adults' "fight brings harm" less "fight pays").
//! `cargo run --release --example aggr_report -- CHECKPOINT [CHECKPOINT ...]`
//! With several checkpoints, it also prints the totals over them.
use fv_mind_lab::wild::{conflict as c, save};

fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    let mut tot = [0u64; c::NEV];
    let (mut adult_deaths, mut violent, mut person_years) = (0u64, 0u64, 0f64);
    for f in &files {
        let raw = std::fs::read(f).unwrap();
        let raw = if f.ends_with(".gz") { panic!("gunzip first") } else { raw };
        let s = save::load(&raw).expect("a checkpoint").sim;
        let n = &s.xa.n;
        for (t, x) in tot.iter_mut().zip(n.iter()) { *t += x; }
        let day = s.day();
        println!("== {f}: mode {} seed {} day {day}", if s.setup.bridge.aggr == c::AGGR_ON { "aggr" } else if s.setup.bridge.aggr == c::AGGR_NULL { "aggrnull" } else if s.setup.bridge.aggr == c::AGGR_NORM0 { "aggrnorm0" } else { "off" }, s.spec.seed);
        let started: u64 = n[c::EV_START..c::EV_START + c::KINDS].iter().sum();
        println!("contests {started} by kind {:?} ({:?})", &n[c::EV_START..c::EV_START + c::KINDS], c::KIND_NAMES);
        let ended: u64 = n[c::EV_TOP..c::EV_TOP + fv_mind_lab::conflict::RUNGS].iter().sum::<u64>().max(1);
        println!("highest rung reached: {}", (0..fv_mind_lab::conflict::RUNGS).map(|r| format!("{} {} ({:.1}%)", fv_mind_lab::conflict::RUNG_NAMES[r], n[c::EV_TOP + r], 100.0 * n[c::EV_TOP + r] as f64 / ended as f64)).collect::<Vec<_>>().join(", "));
        println!("ended by yielding {} / by the rival leaving or going down {}; mean rounds {:.1}", n[c::EV_YIELD], n[c::EV_WON], n[c::EV_ROUNDS] as f64 / ended as f64);
        println!("acts chosen (landed or not): threats {} shoves {} fist blows {} armed blows {}; of the blows, at a rival already down or asleep {}; blows felt {} (from someone known {}); contests seen {}; norm learning harm {} gain {}; kin seen struck {} ambushes {}; anger snaps at a person (each at most a contest's opening) {}; grudges eased by revenge taken {}",
            n[c::EV_THREATS], n[c::EV_SHOVES], n[c::EV_BLOWS], n[c::EV_ARMED], n[c::EV_ON_DOWN], n[c::EV_FELT], n[c::EV_BLAMED], n[c::EV_SEEN], n[c::EV_HARM], n[c::EV_GAIN], n[c::EV_KIN], n[c::EV_AMBUSH], n[c::EV_SNAP], n[c::EV_SATED]);
        println!("world (landed): shoves {} blows {} (armed {}) wounds {} killed {}", s.w.x_aggr.shoves, s.w.x_aggr.blows, s.w.x_aggr.armed, s.w.x_aggr.wounds, s.w.x_aggr.kills);
        // Feuds (lead, 23 Dec): a feud is a pair with 2+ blows landed between them (either way);
        // its length runs from the first blow to the last; the people joined by feuding pairs form
        // a feud's circle, counted in people and in villages (the households it draws in).
        {
            use std::collections::{BTreeMap, BTreeSet};
            let mut pairs: BTreeMap<(u32, u32), (u32, u32, u32)> = BTreeMap::new();
            let mut village: BTreeMap<u32, u8> = BTreeMap::new();
            for &(day, a, b, va, vb, _) in &s.w.x_aggr.log {
                let k = (a.min(b), a.max(b));
                let e = pairs.entry(k).or_insert((0, day, day));
                e.0 += 1; e.1 = e.1.min(day); e.2 = e.2.max(day);
                village.insert(a, va); village.insert(b, vb);
            }
            let feuds: Vec<((u32, u32), (u32, u32, u32))> = pairs.into_iter().filter(|(_, v)| v.0 >= 2).collect();
            let mut lens: Vec<u32> = feuds.iter().map(|(_, v)| v.2 - v.1).collect();
            lens.sort();
            // Circles: union of feuding pairs.
            let mut parent: BTreeMap<u32, u32> = BTreeMap::new();
            fn find(p: &mut BTreeMap<u32, u32>, x: u32) -> u32 { let mut r = x; while let Some(&q) = p.get(&r) { if q == r { break; } r = q; } p.insert(x, r); r }
            for ((a, b), _) in &feuds { parent.entry(*a).or_insert(*a); parent.entry(*b).or_insert(*b); let (ra, rb) = (find(&mut parent, *a), find(&mut parent, *b)); if ra != rb { parent.insert(ra.max(rb), ra.min(rb)); } }
            let keys: Vec<u32> = parent.keys().copied().collect();
            let mut circles: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
            for k in keys { let r = find(&mut parent, k); circles.entry(r).or_default().insert(k); }
            let (people, villages) = circles.values().map(|c| (c.len(), c.iter().filter_map(|p| village.get(p)).collect::<BTreeSet<_>>().len())).max().unwrap_or((0, 0));
            let med = lens.get(lens.len() / 2).copied().unwrap_or(0);
            println!("feuds (pairs with 2+ blows): {} ; length days median {} max {} ; largest circle {} people across {} villages ; circles {}", feuds.len(), med, lens.last().copied().unwrap_or(0), people, villages, circles.len());
        }
        // Deaths by cause, all and adults (15+), from the run's death log.
        let off = s.w.day() - day;
        let mut by = std::collections::BTreeMap::<u8, (u64, u64)>::new();
        for d in s.w.ext3.deaths.iter().filter(|d| d.day >= off) {
            let e = by.entry(d.cause).or_default(); e.0 += 1;
            if d.age as i64 >= 15 * 365 { e.1 += 1; adult_deaths += 1; }
        }
        println!("deaths (cause: all, adults): {}", by.iter().map(|(k, v)| format!("{} {}/{}", fv_mind_lab::wild::world::Cause::ALL[*k as usize].name(), v.0, v.1)).collect::<Vec<_>>().join(", "));
        // Killings outright, and fight wounds that went bad (`ill24`): both are violent deaths.
        let gone_bad = s.w.d24.ill.wound_deaths[fv_mind_lab::wild::vital::WS_VIOLENCE as usize] as u64;
        violent += s.w.x_aggr.kills + gone_bad;
        println!("violent deaths: killed outright {} + fight wounds gone bad {gone_bad}", s.w.x_aggr.kills);
        // Person-years from the population now (a rough measure for a single checkpoint).
        let alive = s.w.bodies.iter().filter(|b| b.alive).count();
        person_years += alive as f64 * day as f64 / 365.0;
        let g = s.folk.iter().enumerate().filter(|(k, v)| !v.mental.dead && s.w.bodies[*k].alive).map(|(_, v)| c::grudges(v)).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        println!("grudges held (living): {} at or over the challenge level, {} at or over the ambush level", g.0, g.1);
        // Norms by village (living adults).
        let mut vill = std::collections::BTreeMap::<u8, (i64, i64, i64, i64)>::new();
        for (k, v) in s.folk.iter().enumerate() {
            if v.mental.dead || !s.w.bodies[k].alive || v.mental.ext.job == fv_mind_lab::wild::bridge::JOB_CHILD { continue; }
            let e = vill.entry(s.home[k]).or_default();
            let (harm, gain) = c::norm_parts(v);
            e.0 += 1; e.1 += c::norm(v) as i64; e.2 += harm as i64; e.3 += gain as i64;
        }
        for (k, (n, norm, harm, gain)) in vill { if n > 0 { println!("village {k}: adults {n} norm {} (harm {} gain {})", norm / n, harm / n, gain / n); } }
    }
    if files.len() > 1 {
        let ended: u64 = tot[c::EV_TOP..c::EV_TOP + fv_mind_lab::conflict::RUNGS].iter().sum::<u64>().max(1);
        println!("== all: contests {:?}; highest rung {:?} ({:.1}% display, {:.1}% fight or armed); adult deaths {adult_deaths}, killings {violent} ({:.1}%); about {:.0} person-years",
            &tot[c::EV_START..c::EV_START + c::KINDS], &tot[c::EV_TOP..c::EV_TOP + fv_mind_lab::conflict::RUNGS], 100.0 * tot[c::EV_TOP] as f64 / ended as f64, 100.0 * (tot[c::EV_TOP + 3] + tot[c::EV_TOP + 4]) as f64 / ended as f64,
            100.0 * violent as f64 / adult_deaths.max(1) as f64, person_years);
    }
}
