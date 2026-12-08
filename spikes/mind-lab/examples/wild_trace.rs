//! Trace one person in a stand-in world: where they are, what their body says, what they do.
//! `cargo run --release --example wild_trace -- MODE SEED PERSON TICKS`
use fv_mind_lab::wild::sim::{Sim, Spec};
use fv_mind_lab::store::Store;
use fv_mind_lab::think::Form;
use fv_mind_lab::wild::fixed::dist;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mode = a.first().cloned().unwrap_or("once+sight+rh0+cons+free+grow+chores".into());
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(1);
    let who: usize = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(0);
    let ticks: usize = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(400);
    let mut s = Sim::build(&Spec::new(&mode, seed, 1));
    let order: Vec<usize> = (0..s.folk.len()).collect();
    for t in 0..ticks {
        s.step(1, &order);
        let b = &s.w.bodies[who];
        let water = s.w.places.iter().filter(|p| p.what.water() && p.amount > 0).map(|p| dist((p.x - b.x) as i64, (p.y - b.y) as i64)).min().unwrap_or(-1);
        let v = &s.folk[who];
        let sc = &v.scene;
        let me = (sc.people[who].x, sc.people[who].y);
        let wt: Vec<(i32, i32)> = sc.things.iter().filter(|t| t.alive && t.kind == fv_mind_lab::people::world::Kind::Water).map(|t| (t.x - me.0, t.y - me.1)).collect();
        if t % 5 == 0 || !b.alive || std::env::var("EVERY").is_ok() { print!("wounds {} asleep {} target {:?} ", b.wounds, b.asleep, match b.act { fv_mind_lab::wild::sense::Act::WalkTo(h) => s.w.resolve(h), _ => None }); println!("t{t} light {} pos ({},{}) water {} m | thirst {} hunger {} cold {} | act {:?} | why {} | water seen {:?} known {}", s.w.sky().level, b.x, b.y, water, sc.people[who].thirst, sc.village.as_ref().unwrap().hunger[who], sc.rhythms.as_ref().map_or(0, |r| r.cold[who]), b.act, v.p.m.last.why.chars().take(60).collect::<String>(), wt, v.p.water_things().len()); }
        if t % 5 == 0 && v.p.m.last.why.contains("nothing pulls") && sc.people[who].thirst > 600 {
            let s2 = sc.sense(who, false);
            let wseen: Vec<_> = s2.seen.iter().filter(|e| e.kind == 4).map(|e| (e.id, e.x - s2.body.x, e.y - s2.body.y, e.available)).collect();
            let lexs: Vec<_> = v.p.lex.iter().filter_map(|&(wd, n)| v.p.m.store.anchor(n).map(|a| (wd, a.xy().0 - me.0, a.xy().1 - me.1))).collect();
            println!("   seen water {:?} lex {:?} scores {:?} ws {:?} mods hunger {} ", wseen, lexs, v.p.m.last.scores.iter().take(6).collect::<Vec<_>>(), v.p.m.last.ws.iter().map(|&n| v.p.m.name(n)).collect::<Vec<_>>(), v.p.m.mods.hunger);
        }
        if t == 770 { for &(pn, _, f) in v.p.m.last.scores.iter() { println!("place {} '{}' felt {f} val {}", pn, v.p.m.name(pn), v.p.m.store.val(pn)); for l in v.p.m.store.links_vec(pn) { println!("    -> {} '{}' ty {} slow {} lval {:?} val {}", l.to, v.p.m.name(l.to), l.ty, l.slow, l.lval, v.p.m.store.val(l.to)); } } }
        if t % 50 == 0 { let pe: Vec<_> = v.p.m.last.percepts.iter().map(|q| (q.kind, q.error, q.expected)).collect(); println!("   percepts {:?} inject {:?}", pe, v.p.m.last.inject.iter().take(12).map(|&(n, a)| (v.p.m.name(n), a)).collect::<Vec<_>>()); }
        if std::env::var("AT").ok().and_then(|x| x.parse::<usize>().ok()) == Some(t) {
            let tr = &s.w.terrain; let p0 = tr.patch_of(b.x, b.y);
            println!("FOLLOW {:?} water here {} n {} e {} s {} w {}", s.w.ext4.walk.get(who), tr.water[p0], tr.water[p0 - tr.w as usize], tr.water[p0 + 1], tr.water[p0 + tr.w as usize], tr.water[p0 - 1]);
            if let fv_mind_lab::wild::sense::Act::WalkTo(h) = b.act { if let Some(fv_mind_lab::wild::world::Target::Place(q)) = s.w.resolve(h) { let p = &s.w.places[q]; let tr = &s.w.terrain;
                println!("TARGET {:?} at ({},{}) dist {} water here {} there {} height here {} there {} detour {:?}", p.what, p.x, p.y, dist((p.x - b.x) as i64, (p.y - b.y) as i64), tr.water[tr.patch_of(b.x, b.y)], tr.water[p.patch as usize], tr.height[tr.patch_of(b.x, b.y)], tr.height[p.patch as usize], s.w.ext4.walk.get(who)); } }
        }
        if !b.alive { println!("died {:?}", b.died); break; }
    }
}
