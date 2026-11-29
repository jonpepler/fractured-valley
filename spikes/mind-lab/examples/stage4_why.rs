//! Round 2, stage 4: why planned hunts lose (diagnostics over valleys).
use fv_mind_lab::hunt::runs4::*;
use fv_mind_lab::hunt::runs::HUNT_TICKS;
fn main() {
    let n: u64 = std::env::args().nth(1).and_then(|x| x.parse().ok()).unwrap_or(300);
    for (name, arm, routes) in [("planned", Arm::Planned, true), ("alone", Arm::Alone, false)] {
        let mut rows = vec![];
        for seed in 1..=n {
            let c = Case4::new(seed, 1, arm, routes);
            let mut v = build4(&c);
            let o: Vec<usize> = (0..4).collect();
            let (mut near2, mut near4, mut seen_ticks, mut first_flee, mut at_home, mut strikes) = (0u32, 0u32, 0u32, None, 0u32, 0u32);
            for t in 0..HUNT_TICKS {
                v.step(1, &o);
                let d = &v.w.deer[0];
                let md = v.w.people.iter().map(|p| (p.x - d.x).abs().max((p.y - d.y).abs())).min().unwrap();
                if md <= 2 { near2 += 1; } if md <= 4 { near4 += 1; }
                if v.folk.iter().any(|p| p.m.last.percepts.iter().any(|q| q.entity == 60)) { seen_ticks += 1; }
                if first_flee.is_none() && v.deer_minds[0].held.response.is_some() { first_flee = Some(t); }
                for (i, p) in v.w.people.iter().enumerate() { let h = v.folk[i].m.home_xy(); if (p.x - h.0).abs().max((p.y - h.1).abs()) <= 2 { at_home += 1; } }
                if d.caught.is_some() { break; }
            }
            strikes += v.w.deer[0].missed;
            let h = v.folk[0].hunt.as_ref().unwrap();
            let joined = v.folk.iter().filter(|p| p.hunt.as_ref().unwrap().log.decisions.iter().any(|d| d.2)).count();
            rows.push((v.w.deer[0].caught.is_some(), near2, near4, seen_ticks, first_flee, at_home, strikes, h.book.signalled, joined));
        }
        let c = rows.iter().filter(|r| r.0).count();
        let avg = |f: &dyn Fn(&(bool, u32, u32, u32, Option<u32>, u32, u32, Option<u32>, usize)) -> u32| rows.iter().map(f).sum::<u32>() / n as u32;
        println!("{name}: caught {c}; ticks a hunter within 2 of the deer {}, within 4 {}; ticks the deer seen by someone {}; person-ticks at home {}; misses {}; deer first fled at {:?} (mean, of {} hunts)",
            avg(&|r| r.1), avg(&|r| r.2), avg(&|r| r.3), avg(&|r| r.5), avg(&|r| r.6), rows.iter().filter_map(|r| r.4).sum::<u32>() / rows.iter().filter(|r| r.4.is_some()).count().max(1) as u32, rows.iter().filter(|r| r.4.is_some()).count());
        if arm == Arm::Planned {
            for j in 0..4 { let s: Vec<_> = rows.iter().filter(|r| r.8 == j).collect(); println!("  joined {j}: {} hunts, caught {}, signalled {}", s.len(), s.iter().filter(|r| r.0).count(), s.iter().filter(|r| r.7.is_some()).count()); }
            let s: Vec<_> = rows.iter().filter(|r| r.7.is_some()).collect(); println!("  signal given in {} hunts, caught {} of them; no signal {}, caught {}", s.len(), s.iter().filter(|r| r.0).count(), n as usize - s.len(), rows.iter().filter(|r| r.7.is_none() && r.0).count());
            let nf = rows.iter().filter(|r| r.4.is_none()).count(); println!("  the deer never fled in {nf} hunts (caught {})", rows.iter().filter(|r| r.4.is_none() && r.0).count());
        }
    }
}
