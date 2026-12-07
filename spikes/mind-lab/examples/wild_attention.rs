//! Attention crowding: what fills the workspace, and arousal, by part of the day (people only,
//! awake, alive). For each part of the day: thinks seen, mean arousal and stress, and the mean
//! share of workspace slots held by people (others' nodes, "a person", "someone"), places, the
//! body's needs and their objects, and anything else.
//! `cargo run --release --example wild_attention -- MODE SEED DAYS`
use fv_mind_lab::graph::tag;
use fv_mind_lab::think::Form;
use fv_mind_lab::wild::sim::{Sim, Spec};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mode = a.first().cloned().unwrap_or("once+sight+rh0+cons+free+grow+chores".into());
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(1);
    let days: u64 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(3);
    let mode = match mode.split_once('+') { Some(("R", rest)) => format!("{}+{rest}", fv_mind_lab::wild::sim::R), _ if mode == "R" => fv_mind_lab::wild::sim::R.to_string(), _ => mode };
    let mut s = Sim::build(&Spec::new(&mode, seed, days as u32));
    let order: Vec<usize> = (0..s.folk.len()).collect();
    // per part of the day: n, arousal, stress, people, places, needs, other (slots), ws size,
    // people in sight, people in sight that surprised (error at least `IGNORE_BELOW`)
    let mut acc = [[0i64; 18]; 6];
    for _ in 0..days * 360 {
        s.step(4, &order);
        for (i, v) in s.folk.iter().enumerate() {
            if !s.w.bodies[i].alive || s.w.bodies[i].asleep || v.mental.last_think + 240 < v.mental.clock { continue; }
            let m = &v.p.m;
            let tod = (v.mental.tod as usize).min(5);
            let ids = v.p.ids;
            let mut c = [0i64; 4];
            for &n in &m.last.ws {
                let nm = m.name(n);
                let t = m.store.tags(n);
                let k = if v.p.pnode.contains(&n) || nm == "a person" || nm == "someone" { 0 } else if t & tag::PLACE != 0 { 1 } else if t & tag::BODY != 0 || [ids.water, ids.food, ids.rest, ids.thirst, ids.hunger, ids.fatigue].contains(&n) { 2 } else { 3 };
                c[k] += 1;
            }
            let r = &mut acc[tod];
            r[0] += 1; r[1] += m.mods.arousal as i64; r[2] += m.mods.stress as i64;
            for k in 0..4 { r[3 + k] += c[k]; }
            r[7] += m.last.ws.len() as i64;
            for q in m.last.percepts.iter().filter(|q| v.p.pnode.contains(&q.node)) { r[8] += 1; if q.error >= fv_mind_lab::mind::IGNORE_BELOW { r[9] += 1; } }
            let me = (v.scene.people[i].x, v.scene.people[i].y);
            for q in m.last.percepts.iter().filter(|q| !v.p.pnode.contains(&q.node) && q.error >= fv_mind_lab::mind::IGNORE_BELOW) { if m.kinds[q.kind as usize].landmark { r[10] += 1; r[14] += (q.x - me.0).abs().max((q.y - me.1).abs()) as i64; if q.place.is_none() { r[15] += 1; } r[16] += q.error as i64; if m.cfg.habituate && q.expected > 0 { r[17] += 1; } } else { r[11] += 1; } }
            r[12] += m.last.absent.len() as i64;
            r[13] += m.mods.fatigue as i64;
        }
    }
    println!("{mode} seed {seed}, {days} days");
    println!("part of day  thinks  arousal  stress  | workspace share: people  places  needs  other (slots) | people in sight a think, surprising");
    for (t, r) in acc.iter().enumerate() {
        if r[0] == 0 { continue; }
        let ws = r[7].max(1) as f64;
        println!("{:10} {:>8} {:>8} {:>7}  | {:>5.0}% {:>6.0}% {:>6.0}% {:>6.0}%  ({:.1})", fv_mind_lab::people::api::TOD_NAMES[t], r[0], r[1] / r[0], r[2] / r[0], r[3] as f64 * 100.0 / ws, r[4] as f64 * 100.0 / ws, r[5] as f64 * 100.0 / ws, r[6] as f64 * 100.0 / ws, ws / r[0] as f64);
        println!("{:>60} people in sight {:.2}, surprising {:.2}; surprising landmarks {:.2}, other things {:.2}; absences {:.2}; fatigue {}; surprising landmarks: mean cells away {:.1}, at no place {:.0}%, mean error {}, some expectation {:.0}%", "", r[8] as f64 / r[0] as f64, r[9] as f64 / r[0] as f64, r[10] as f64 / r[0] as f64, r[11] as f64 / r[0] as f64, r[12] as f64 / r[0] as f64, r[13] / r[0], r[14] as f64 / r[10].max(1) as f64, r[15] as f64 * 100.0 / r[10].max(1) as f64, r[16] / r[10].max(1), r[17] as f64 * 100.0 / r[10].max(1) as f64);
    }
}
