//! What people and animals sound like, in numbers: each act's level and octaves.
//! `steps_probe [who] [ground] [m/s]`, or all of them.
use fv_body::{body::*, units::*, Act as Does, Bodies};
use fv_sound::creatures::Creatures;
use fv_sound::scenes::{path, Lie};
use fv_sound::{hear_all, BANDS};

fn db(pj: f64, s: f64) -> f64 { 10.0 * (pj / s).max(1.0).log10() }

fn main() {
    let of = |n: &str| match n {
        "man" => (Build::MAN, [1.4, 3.0]), "child" => (Build::child(false, 6), [1.0, 2.2]), "deer" => (Build::DEER, [1.0, 5.0]),
        "hare" => (Build::HARE, [0.8, 3.0]), "vole" => (vole(), [0.3, 0.8]), _ => (Build::GREAT_TIT, [0.2, 0.3]),
    };
    println!("who    m/s  ground        steps | one step at 2.5 m: dB in a tenth of a second | 63 .. 8k, dB under the loudest | blow, press, brush dB");
    let only: Vec<String> = std::env::args().skip(1).collect();
    let want = |i: usize, name: &str| only.get(i).is_none_or(|a| a == "all" || a == name);
    for who in ["man", "child", "deer", "hare", "vole", "tit"] {
        if !want(0, who) { continue }
        let (build, speeds) = of(who);
        for lie in [Lie::Rock, Lie::Soil(80), Lie::Soil(150), Lie::Soil(300), Lie::Grass, Lie::Litter, Lie::Ash] {
            if !want(1, &format!("{lie:?}")) { continue }
            for v in speeds {
                if !want(2, &format!("{v}")) { continue }
                let (mut sim, _) = path(lie);
                let mut bodies = Bodies::default();
                let id = bodies.place(8, 16, 5, build, &sim.world);
                let mut c = Creatures::default();
                c.sense(&sim, &bodies.list);
                bodies.act(id, Does::WalkTo { goal: [8_800_000, 1_650_000], speed: mm_s((v * 1000.0) as i64) }, &mut sim);
                let (mut steps, mut all, mut parts, mut ticks) = (0, [0f64; BANDS], [0f64; 3], 0);
                for t in 0..60 {
                    bodies.write_loads(&mut sim.world);
                    sim.step();
                    bodies.step(&mut sim);
                    let ev = c.sense(&sim, &bodies.list);
                    ticks += 1;
                    if std::env::var("SHOW").is_ok() { for e in &ev { let k = e.strike.as_ref(); println!("{t:3} {:?} {} pJ at {:?} on {} | {:?}", e.cause.unwrap().act, e.strength, e.at, e.material, k.map(|s| (s.click, s.thump, s.crunch, s.mass_g, s.speed_mm_s))) } }
                    // Heard 2.5 m off to the side, wherever it is.
                    let at = bodies.list[0].pos.map(|v| (v / CELL) as i32);
                    for h in hear_all(&sim.world, [at[0], at[1] - 20, at[2] + 14], &ev, 99) {
                        let t = if h.kind.transient() { 1.0 } else { 0.05 };
                        for b in 0..BANDS { all[b] += h.bands[b] as f64 * t }
                        let k = match h.cause.unwrap().act { fv_sound::Act::Lands(_) | fv_sound::Act::Slaps(_) => 0, fv_sound::Act::Presses(_) => 1, _ => 2 };
                        parts[k] += h.total() as f64 * t;
                    }
                    steps += ev.iter().filter(|e| matches!(e.cause.unwrap().act, fv_sound::Act::Lands(_))).count();
                }
                let n = steps.max(1) as f64;
                let top = all.iter().copied().fold(1.0, f64::max);
                let bands: Vec<String> = all.iter().map(|b| format!("{:3.0}", 10.0 * (b.max(1.0) / top).log10())).collect();
                println!("{who:6} {v:3.1}  {:12} {steps:3} in {:.1} s | {:3.0} | {} | {:3.0} {:3.0} {:3.0}", format!("{lie:?}"), ticks as f64 / 20.0, db(all.iter().sum::<f64>() / n, 0.1), bands.join(" "), db(parts[0] / n, 0.1), db(parts[1] / n, 0.1), db(parts[2] / n, 0.1));
            }
        }
    }
}

/// A hare's build brought down to a bank vole's 25 g: fv-body has no vole.
fn vole() -> Build {
    let h = Build::HARE;
    let r = |v: i64| v * 193 / 1000; // (25 g / 3.5 kg)^(1/3)
    let Plan::Quadruped(q) = h.plan else { unreachable!() };
    Build { height: r(h.height), leg: r(h.leg), mass: 25_000_000, fat: 2_000_000, plan: Plan::Quadruped(Quad { body: r(q.body), half_width: r(q.half_width), max_hz: 10_000, ..q }), ..h }
}
