//! The cost of minds at human speed (12.34; `fv_mind_lab::long::speed`). A benchmark only.
//!
//! `human_speed [--people 20] [--seed 1] [--warm 10] [--days 3] [--mode M]...`, or
//! `human_speed --from run-dir/ck-000360.bin [--days 3]` (the run's arm, from where it was saved).
//! The human-speed model needs the need-change gate (`clear`) in the arm; without it only
//! today's cost is shown.
use fv_mind_lab::long::checkpoint::RunSpec;
use fv_mind_lab::long::speed::{measure, measure_from, model};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let num = |k: &str, d: u64| get(k).map_or(d, |v| v.parse().expect("a number"));
    let (people, seed, warm, days) = (num("--people", 20) as usize, num("--seed", 1), num("--warm", 10) as u32, num("--days", 3) as u32);
    let mut modes: Vec<String> = a.iter().enumerate().filter(|(i, x)| *i > 0 && a[i - 1] == "--mode" && !x.is_empty()).map(|(_, x)| x.clone()).collect();
    if modes.is_empty() { modes = vec!["s5+once+sight+rh0+cons+free+grow".into(), "s5+once+sight+rh0+cons+free+grow+clear+distance+clock+seeds+mimic".into()]; }
    let from = get("--from").map(|f| fv_mind_lab::long::checkpoint::load(&std::fs::read(&f).expect("read the checkpoint")).unwrap_or_else(|e| panic!("{e}")));
    if let Some(l) = &from { modes = vec![l.spec.mode.clone()]; }
    let mut from = from;
    for m in &modes {
        let (s, people, warm) = match from.take() {
            Some(l) => { let d = l.valley.w.tick / fv_mind_lab::people::scenarios::DAY; let n = l.valley.folk.len(); let setup = l.spec.setup(); (measure_from(l.valley, &setup, days), n, d) }
            None => (measure(&RunSpec::new(m, seed, people, warm + days), warm, days), people, warm),
        };
        let md = model(&s);
        let per = |t: &fv_mind_lab::long::speed::Tally| format!("{:>9.1} µs  x{:>7}", t.us(), t.n);
        println!("== {m}: {people} people, seed {seed}, days {warm}..{}", warm + days);
        println!("reflex check       {}", per(&s.reflex));
        println!("tick, glance acted {}", per(&s.glance));
        println!("tick, full think   {}", per(&s.full));
        println!("tick, asleep       {}", per(&s.asleep));
        println!("tick, skipped      {}", per(&s.skipped));
        println!("night's sleep      {}", per(&s.night));
        println!("of the ticks, in spreading: glance-acted {:.1} µs, full {:.1} µs", s.spread_glance.us(), s.spread_full.us());
        let pt = (s.glance.n + s.full.n + s.asleep.n + s.skipped.n).max(1);
        println!("real people+animals pass per person-tick {:.1} µs (copies' mean {:.1} µs)", s.real_ns as f64 / pt as f64 / 1000.0, md.today_tick_us);
        println!("today: {:.1} µs a mind tick, {:.0} µs a mind-day (with sleep)", md.today_tick_us, md.today_day_us);
        if s.glance.n == 0 { println!("(no glances: this arm has no need-change gate, so no human-speed model)"); continue; }
        println!("human speed: {:.1} µs per mind per awake game-second, {:.1} asleep, {:.1} averaged; {:.0} µs ({:.2} s) per mind-day = {:.0}x today", md.awake_s_us, md.asleep_s_us, md.mean_s_us, md.day_us, md.day_us / 1e6, md.day_us / md.today_day_us);
        println!("  of a day: reflexes {:.0}%, perception steps {:.0}%, full thinks {:.0}%, sleep {:.0}%; full thinks {:.1} a person-day; awake {:.0}% of ticks",
            100.0 * md.parts[0] / md.day_us, 100.0 * md.parts[1] / md.day_us, 100.0 * md.parts[2] / md.day_us, 100.0 * md.parts[3] / md.day_us, md.full_per_day, 100.0 * md.awake_share);
        for n in [200.0, 1000.0, 5000.0] {
            let rt = n * md.mean_s_us / 1e6;
            let ch = n * md.day_us * 365.0 * 20.0 / 3.6e9;
            let today = n * md.today_day_us * 365.0 * 20.0 / 3.6e9;
            println!("  {n:>5} minds: {rt:>7.2} cores for real time; 20 years {ch:>10.0} core-hours ({:.0} days on 4 cores; today's rate {today:.0} core-hours)", ch / 4.0 / 24.0);
        }
    }
}
