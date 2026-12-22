//! Why minds travel or don't (WO26 travel diagnosis): runs the perf valley and, at every think,
//! tallies per species the reason the mind gave (numbers stripped), the hunger band, and what its
//! sight held (food patches available here / elsewhere, cover).
use fv_wildlife::body::Intent;
use fv_wildlife::brain::{MindBrain, kind};
use fv_wildlife::sim::{Brain, Cause, Sim};
use fv_wildlife::species::*;
use fv_wildlife::units::*;
use std::collections::BTreeMap;
struct Spy { b: MindBrain, why: [BTreeMap<String, u64>; 4], ctx: [BTreeMap<String, u64>; 4], samples: Vec<String>, from_day: u32 }
fn strip(s: &str) -> String { let mut o = String::new(); let mut prev = ' '; for c in s.chars() { let c = if c.is_ascii_digit() || c == '-' { '#' } else { c }; if !(c == '#' && prev == '#') { o.push(c); } prev = c; } o }
impl Brain for Spy {
    fn decide(&mut self, sim: &Sim, i: usize) -> Intent {
        let t0 = self.b.thinks;
        let it = self.b.decide(sim, i);
        if self.b.thinks > t0 && (sim.tick - fv_wildlife::sim::EPOCH) / DAY >= self.from_day {
            let a = &sim.animals[i];
            let k = self.b.minds.binary_search_by_key(&a.id, |w| w.id).unwrap();
            let m = &self.b.minds[k].mind;
            let w = strip(&m.last.why);
            *self.why[a.sp as usize].entry(w.clone()).or_default() += 1;
            // Sight: food patches here / elsewhere, available or not.
            let (tx, ty) = sim.valley.tile_of(a.x, a.y);
            let (px, py) = (tx / 4, ty / 4);
            let hab = sim.valley.tile_at(a.x, a.y).hab as usize;
            let act = match it { Intent::Sleep => "sleep", Intent::Forage{..} => "forage", Intent::Walk{..} => "walk", Intent::Rest => "rest", _ => "other" };
            let mut c = format!("{act} in hab{hab}");
            // Foxes awake and wanting food with nothing worth eating in sight: what they do.
            if a.sp == 2 && !w.starts_with("napping") && m.mods.hunger >= 150 && !self.b.food_seen { c = format!("NOTHING IN SIGHT: {} -> {act}", w.split(" (").next().unwrap()); }
            *self.ctx[a.sp as usize].entry(c).or_default() += 1;
            if self.samples.len() < 400 && a.sp != 2 && (sim.tick % 97 == 0) {
                self.samples.push(format!("t{} sp{} id{} at({},{}) hunger~{} intent {:?} | {} | percepts {:?} | scores {:?}", sim.tick, a.sp, a.id, px, py, m.mods.hunger, it, m.last.why,
                    m.last.percepts.iter().map(|p| (kind::NAMES[p.kind as usize], p.x, p.y, p.place)).collect::<Vec<_>>(), m.last.scores.iter().take(6).map(|s| (m.name(s.0), s.1, s.2)).collect::<Vec<_>>()));
            }
        }
        it
    }
    fn born(&mut self, s: &Sim, id: u32) { self.b.born(s, id) }
    fn died(&mut self, id: u32, c: Cause) { self.b.died(id, c) }
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let days: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(4);
    let size = 125;
    let seed = 1u64;
    let mut s = Sim::new(seed, size, size);
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let km2 = (size as i64 * 8).pow(2) / 1_000_000;
    let mut k = 0u64;
    for (sp, per_km2) in [(ROE_I, 10i64), (HARE_I, 15), (FOX_I, 1), (TIT_I, 40)] {
        for j in 0..(per_km2 * km2).max(2) {
            k += 1;
            let x = (fv_mind_lab::rng::hash(seed, k, 1, 0xf0) % w as u64) as i32; let y = (fv_mind_lab::rng::hash(seed, k, 2, 0xf0) % h as u64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].mature_d + 100, x, y);
        }
    }
    s.close_books();
    let mut b = MindBrain::new();
    b.bounded = args.iter().skip(2).any(|s| s == "bounded");
    s.sw.patch_foraging = args.iter().skip(2).any(|s| s == "foraging");
    b.adopt(&s);
    let mut spy = Spy { b, why: Default::default(), ctx: Default::default(), samples: vec![], from_day: days.saturating_sub(2) };
    let mut hab = [[[0u64; 5]; 5]; 4];
    // Per species: distance walked (cm) and how many patch changes (32 m) per day.
    let mut moved = [0i64; 4]; let mut pch = [0u64; 4]; let mut last: BTreeMap<u32, (i32, i32)> = Default::default();
    for t in 0..days * DAY { s.step(&mut spy);
        if t >= days.saturating_sub(2) * DAY { for a in &s.animals {
            let k = match a.intent { Intent::Sleep => 0, Intent::Forage{..} => 1, Intent::Walk{..} | Intent::Flee{..} | Intent::Chase{..} => 2, Intent::Rest => 3, _ => 4 };
            hab[a.sp as usize][k][s.valley.tile_at(a.x, a.y).hab as usize] += 1;
            moved[a.sp as usize] += a.moved as i64;
            let p = (a.x / 3200, a.y / 3200);
            if let Some(q) = last.insert(a.id, p) { if q != p { pch[a.sp as usize] += 1; } }
        } }
    }
    for sp in 0..4 { let n = s.animals.iter().filter(|a| a.sp == sp as u8).count().max(1) as f64;
        println!("{} per animal-day: walked {:.0} m, patch changes {:.1}; [sleep, forage, move, rest, other] x [water, meadow, open, scrub, wood] {:?}", ALL[sp].name, moved[sp] as f64 / 100.0 / n / 2.0, pch[sp] as f64 / n / 2.0, hab[sp]); }
    for sp in 0..4 {
        println!("== {}", ALL[sp].name);
        let tot: u64 = spy.why[sp].values().sum();
        let mut v: Vec<_> = spy.why[sp].iter().collect(); v.sort_by_key(|x| std::cmp::Reverse(*x.1));
        for (w, n) in v.iter().take(14) { println!("  {:5.1}% {}", **n as f64 * 100.0 / tot as f64, w); }
        println!("  ctx {:?}", spy.ctx[sp]);
    }
    for (id, c, why) in &spy.b.obits { println!("obit {id} {c:?}: {why}"); }
    for l in spy.samples.iter().take(120) { println!("{l}"); }
}
