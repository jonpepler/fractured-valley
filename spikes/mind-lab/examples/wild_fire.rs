//! A fire test: dry, windy weather, a fire lit 1.5 km upwind of village 0. Does the danger
//! channel's reflex move people, does the fire spread and jump, who is burnt?
//! `cargo run --release --example wild_fire -- MODE [HOURS] [WIND_DM_S] [DRY]`
//! Prints the area burnt (patches burnt out or burning × 0.09 km²) and how far the fire reached
//! downwind and across, so spread rates can be read off against the target ranges.
//! `TURN=H,A`: after H hours the wind turns by A 4096ths of a turn (1024: a right angle), so a flank
//! becomes a head.
use fv_mind_lab::wild::sim::{Sim, Spec};
use fv_mind_lab::wild::fixed;
fn main() {
    let mode = std::env::args().nth(1).unwrap_or("once+sight+rh0+cons+free+grow+chores".into());
    let a: Vec<String> = std::env::args().collect();
    let hours: usize = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(16);
    let wind: i32 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(90);
    let dry: i32 = a.get(4).and_then(|x| x.parse().ok()).unwrap_or(950);
    let mut s = Sim::build(&Spec::new(&mode, 1, 1));
    let order: Vec<usize> = (0..s.folk.len()).collect();
    s.w.weather.dry = dry; s.w.weather.wind = wind;
    let hut = s.w.places[s.w.huts[0].0].clone();
    let (dx, dy) = fixed::along(s.w.weather.wind_from, 1_500);
    let p = s.w.terrain.patch_of(hut.x + dx as i32, hut.y + dy as i32) as u32;
    println!("lit: {}", s.w.ignite(p));
    let w_from = s.w.weather.wind_from;
    let turn: Option<(usize, i32)> = std::env::var("TURN").ok().and_then(|x| { let (a, b) = x.split_once(',')?; Some((a.parse().ok()?, b.parse().ok()?)) });
    for t in 0..hours * 15 {
        let wf = match turn { Some((h, a)) if t >= h * 15 => (w_from + a).rem_euclid(4096), _ => w_from };
        s.w.weather.dry = dry; s.w.weather.wind = wind; s.w.weather.wind_from = wf; s.w.weather.wet = false;
        s.step(1, &order);
        if t % 30 == 29 {
            let refl: u64 = s.folk.iter().map(|v| v.mental.stats.reflexes).sum();
            let near = s.w.bodies.iter().filter(|b| b.village == 0 && b.alive && fixed::dist((b.x - hut.x) as i64, (b.y - hut.y) as i64) < 1500).count();
            let burnt = s.w.bodies.iter().filter(|b| b.died.is_some_and(|d| d.1 == fv_mind_lab::wild::world::Cause::Fire)).count();
            let tr = &s.w.terrain;
            let (o0, o1) = (p as i32 % tr.w, p as i32 / tr.w);
            let wto = (w_from + 2048) % 4096;
            let (mut down, mut across) = (0i64, 0i64);
            let all: Vec<u32> = s.w.burning.iter().map(|b| b.patch).chain((0..s.w.fuel.len() as u32).filter(|&q| s.w.fuel[q as usize] == 0 && tr.veg[q as usize] > 0 && tr.water[q as usize] == 0 && fixed::dist((q as i32 % tr.w - o0) as i64, (q as i32 / tr.w - o1) as i64) < 400)).collect();
            for &q in &all { let (dx, dy) = ((q as i32 % tr.w - o0) as i64 * 300, (q as i32 / tr.w - o1) as i64 * 300); let (ux, uy) = fixed::along(wto, 4096); down = down.max((dx * ux + dy * uy) / 4096); across = across.max(((dx * uy - dy * ux) / 4096).abs()); }
            println!("   area {:.1} km², head {:.1} km downwind, {:.1} km across (each side)", all.len() as f64 * 0.09, down as f64 / 1000.0, across as f64 / 1000.0);
            println!("{:>4} min: burning {} patches, burnt out {}, ember jumps {}, reflex flights {}, village 0 people within 1.5 km of the hut {}, burnt to death {}, pain>300 {}", (t + 1) * 4, s.w.burning.len(), s.w.stats.patches_burnt, s.w.stats.spotting, refl, near, burnt, s.w.bodies.iter().filter(|b| b.pain > 300).count());
        }
    }
}
