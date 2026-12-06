//! Why very needy people don't go: for everyone whose felt thirst or hunger is at least `AT`
//! (default 700) and who isn't drinking or eating, print (every hour, at most `MAX` lines a person)
//! the last think's reason, what was on the mind, and how each known place that answers the need
//! scored against the walking bar.
//! `cargo run --release --example wild_why -- MODE SEED DAYS [AT] [MAX]`
use fv_mind_lab::store::Store;
use fv_mind_lab::wild::fixed::dist;
use fv_mind_lab::wild::sim::{Sim, Spec};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mode = a.first().cloned().unwrap_or("once+sight+rh0+cons+free+grow+chores".into());
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(1);
    let days: u64 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(4);
    let at0: i32 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(700);
    // A negative AT: everyone that needy, whatever they are doing.
    let (at, all) = (at0.abs(), at0 < 0);
    let max: usize = a.get(4).and_then(|x| x.parse().ok()).unwrap_or(3);
    let mut s = Sim::build(&Spec::new(&mode, seed, days as u32));
    let order: Vec<usize> = (0..s.folk.len()).collect();
    let mut lines = vec![0usize; s.folk.len()];
    let ticks = days * 360;
    let mut was_alive = vec![true; s.folk.len()];
    let mut stuck = vec![0u32; s.folk.len()];
    let mut pos: Vec<(i32, i32)> = s.w.bodies.iter().map(|b| (b.x, b.y)).collect();
    let mut stuck_ticks = 0u64; let mut walk_ticks = 0u64;
    let mut last_why: Vec<Vec<String>> = vec![vec![]; s.folk.len()];
    for t in 0..ticks {
        s.step(4, &order);
        for i in 0..s.folk.len() {
            let b = &s.w.bodies[i];
            if b.alive && matches!(b.act, fv_mind_lab::wild::sense::Act::Walk { .. } | fv_mind_lab::wild::sense::Act::WalkTo(_)) {
                walk_ticks += 1;
                if (b.x, b.y) == pos[i] { stuck[i] += 1; stuck_ticks += 1; } else { stuck[i] = 0; }
            } else { stuck[i] = 0; }
            pos[i] = (b.x, b.y);
            let w = format!("{:?} | {}", s.w.bodies[i].act, s.folk[i].p.m.last.why.chars().take(50).collect::<String>());
            if s.w.bodies[i].alive && last_why[i].last() != Some(&w) { last_why[i].push(w); if last_why[i].len() > 4 { last_why[i].remove(0); } }
            if was_alive[i] && !s.w.bodies[i].alive {
                was_alive[i] = false;
                let b = &s.w.bodies[i];
                let near_w = s.w.places.iter().filter(|p| p.what.water() && p.amount > 0).map(|p| dist((p.x - b.x) as i64, (p.y - b.y) as i64)).min().unwrap_or(-1);
                let hut = s.w.places[s.w.huts[b.village as usize].0].clone();
                let tgt = match b.act { fv_mind_lab::wild::sense::Act::WalkTo(h) => s.w.resolve(h).map(|t| { let (x, y) = s.w.target_xy(t); (format!("{:?}", match t { fv_mind_lab::wild::world::Target::Place(q) => format!("{:?}", s.w.places[q].what), o => format!("{o:?}") }), dist((x - b.x) as i64, (y - b.y) as i64)) }), _ => None };
                println!("   target {:?}; mind at {:?}; stuck {} ticks", tgt, s.folk[i].mental.me, stuck[i]);
                println!("DEATH day {} person {i} {:?} nearest water {near_w} m, home {} m; last: {:?}", t / 360, b.died, dist((hut.x - b.x) as i64, (hut.y - b.y) as i64), last_why[i]);
            }
        }
        if t % 15 != 0 && std::env::var("WHO").is_err() { continue; }
        for i in 0..s.folk.len() {
            let b = &s.w.bodies[i];
            if !b.alive || lines[i] >= max { continue; }
            let v = &s.folk[i];
            let sc = &v.scene;
            let thirst = sc.people[i].thirst;
            let hunger = sc.village.as_ref().unwrap().hunger[i];
            let water_need = thirst >= at;
            if let Ok(w) = std::env::var("WHO") { if w.parse::<usize>().ok() != Some(i) { continue; } }
            if !water_need { continue; }
            if !all && matches!(b.act, fv_mind_lab::wild::sense::Act::Drink(_) | fv_mind_lab::wild::sense::Act::Eat(_) | fv_mind_lab::wild::sense::Act::Sleep) { continue; }
            if !all && v.p.m.last.why.starts_with("walk to") { continue; }
            lines[i] += 1;
            let m = &v.p.m;
            let ids = v.p.ids;
            let want = if water_need { ids.water } else { ids.food };
            let near_w = s.w.places.iter().filter(|p| p.what.water() && p.amount > 0).map(|p| dist((p.x - b.x) as i64, (p.y - b.y) as i64)).min().unwrap_or(-1);
            let top = m.last.ws.first().map(|&n| m.st.get(n)).unwrap_or(0);
            println!("   body at ({},{}) mind me {:?} cell ({},{}); walked {:?}", b.x, b.y, v.mental.me, fv_mind_lab::wild::bridge::cell(v.mental.me.0), fv_mind_lab::wild::bridge::cell(v.mental.me.1), b.moved);
            println!("day {} t{} person {i} thirst {thirst} hunger {hunger} fatigue {} arousal {} stress {} | nearest water {near_w} m | act {:?} | why {}", t / 360, t, m.mods.fatigue, m.mods.arousal, m.mods.stress, b.act, m.last.why);
            println!("   on mind (top {top}, {} wanted {}): {:?}", m.name(want), m.st.get(want), m.last.ws.iter().take(14).map(|&n| (m.name(n), m.st.get(n))).collect::<Vec<_>>());
            let me = (sc.people[i].x, sc.people[i].y);
            let sn = sc.sense(i, false);
            let fl = m.desperate_floors(&sn, &|n| m.st.get(n), top.max(1));
            println!("   floors {:?}; puzzle {:?}; expect water at places {:?}", fl.iter().map(|&(p, f, t)| (m.name(p), f, t)).collect::<Vec<_>>(), m.puzzle.map(|z| (m.name(m.place_nodes[z.place]), z.strength)),
                (0..m.place_nodes.len()).filter(|&pi| m.expect[pi][fv_mind_lab::mind::key(4, false)] > 0).map(|pi| (m.name(m.place_nodes[pi]), m.expect[pi][fv_mind_lab::mind::key(4, false)], m.place_learnt(pi))).collect::<Vec<_>>());
            // Known places that hold the wanted thing.
            for (k, &(_, n)) in m.entity_nodes.iter().enumerate() {
                let kd = m.entity_kinds[k];
                let is = if water_need { kd == fv_mind_lab::people::world::Kind::Water.k() } else { kd == fv_mind_lab::people::world::Kind::Berry.k() };
                if !is { continue; }
                let Some(an) = m.store.anchor(n) else { continue };
                let (x, y) = an.xy();
                let pl = m.place_nodes.iter().copied().find(|&p| m.store.anchor(p).is_some_and(|q| q.xy() == (x, y)));
                let sc_ = pl.and_then(|p| m.last.scores.iter().find(|s| s.0 == p).copied());
                println!("     {} at {} cells: thing act {} place {:?} act {} score {:?} in ws {}", m.name(n), dist((x - me.0) as i64, (y - me.1) as i64), m.st.get(n), pl.map(|p| m.name(p)), pl.map_or(0, |p| m.st.get(p)), sc_, pl.is_some_and(|p| m.last.ws.contains(&p)));
            }
        }
    }
    println!("walking ticks {walk_ticks}, of them not moving {stuck_ticks}");
    let dead: Vec<_> = s.w.bodies.iter().filter_map(|b| b.died).collect();
    println!("dead {} of {}: {:?}", dead.len(), s.w.bodies.len(), dead.iter().fold([0; 5], |mut c, d| { c[d.1 as usize] += 1; c }));
}
