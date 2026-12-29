//! `germs22` (WO22, `wild::germs`): loads for `ill24` from simple kinetics. Off, nothing changes;
//! `germs22-standin` gives exactly `ill24`'s run; on, it is deterministic across threads and
//! save/resume.

use fv_mind_lab::wild::germs::{self, ExtG22, G22_STANDIN, GERMS, GERMS22};
use fv_mind_lab::wild::sim::{Setup, Sim, Spec, FIXES10B, FIXES15, FIXES4, FIXES5, FIXES6, FIXES7, FIXES8, FIXES9D, R_PARTS};
use fv_mind_lab::wild::vital::{Loads, ILL24};
use fv_mind_lab::wild::world::{What, World, TICK};

/// R12 + ill24 + germs22, seed 3, 8 days (`germs22_resumes_exactly_on_any_threads`). Moved 29 Dec:
/// `herewalk` on by default (a walk to where the body already is is no longer offered).
const PIN_R12_ILL24_GERMS22_8D: u64 = 0x9aa3ab36aeb273a8;

const MODE: &str = "once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1";
fn r12() -> String { format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES15}+cap24+bfast") }

/// The world's state hash with `germs22`'s switch bits taken out (the bits are hashed with the
/// switches, so a stand-in run's own hash differs from `ill24`'s by them alone).
fn hash_without_bits(w: &World) -> u64 { let mut w = w.clone(); w.sw.d24 &= !(GERMS22 | G22_STANDIN); w.state_hash() }

#[test]
fn germs22_is_off_unless_named_and_needs_ill24() {
    assert_eq!(Setup::of(&format!("{}+ill24", r12())).sw.d24, ILL24);
    assert_eq!(Setup::of(&format!("{}+ill24+germs22", r12())).sw.d24, ILL24 | GERMS22);
    assert_eq!(Setup::of(&format!("{}+ill24+germs22-standin", r12())).sw.d24, ILL24 | GERMS22 | G22_STANDIN);
    // Without `ill24` it does nothing and isn't hashed.
    assert_eq!(Setup::of(&format!("{}+germs22", r12())).sw.d24, 0);
    // Off: no state.
    let mut s = Sim::build(&Spec::new(&format!("{}+ill24", r12()), 3, 2));
    s.run_days(2, 1);
    assert_eq!(s.w.g22, ExtG22::default());
    assert!(!s.w.germs22());
}

#[test]
fn germs22_standin_gives_ill24s_run_exactly() {
    // Day by day over 240 days: deaths, births, illness cases and the living, and at the end the
    // whole world's state (less the switch bits).
    let days = 240;
    let run = |m: &str| {
        let mut s = Sim::build(&Spec::new(m, 3, days));
        let order: Vec<usize> = (0..s.people()).collect();
        let mut log = vec![];
        for _ in 0..days {
            for _ in 0..86_400 / TICK as usize { s.step(2, &order); }
            let w = &s.w;
            log.push((w.ext3.deaths.len(), w.ext3.births.len(), w.d24.ill.cases, w.bodies.iter().filter(|b| b.alive).count()));
        }
        (log, s)
    };
    let (a, sa) = run(&format!("{}+ill24", r12()));
    let (b, sb) = run(&format!("{}+ill24+germs22-standin", r12()));
    let last = a.last().unwrap();
    println!("ill24 alone vs germs22-standin, {days} days: deaths {}, births {}, cases {:?}, living {}", last.0, last.1, last.2, last.3);
    assert!(last.2.iter().sum::<u32>() > 0, "illness happens");
    assert_eq!(a, b);
    assert_eq!(sb.w.g22, ExtG22::default(), "the stand-in keeps no state");
    assert_eq!(hash_without_bits(&sa.w), hash_without_bits(&sb.w));
    assert_ne!(sa.state_hash(), sb.state_hash(), "the switch bits are hashed");
}

#[test]
fn germs22_resumes_exactly_on_any_threads() {
    let mode = format!("{}+ill24+germs22", r12());
    let mut a = Sim::build(&Spec::new(&mode, 3, 8));
    a.run_days(4, 1);
    assert!(a.w.g22 != ExtG22::default(), "the part keeps state");
    let bytes = fv_mind_lab::wild::save::save(&mut a, &[]);
    let mut b = fv_mind_lab::wild::save::load(&bytes).expect("loads").sim;
    assert_eq!(a.w.g22, b.w.g22);
    a.run_days(4, 1); b.run_days(4, 4);
    assert_eq!(a.state_hash(), b.state_hash(), "resumed on 4 threads equals unbroken on 1");
    let mut c = Sim::build(&Spec::new(&mode, 3, 8));
    c.run_days(8, 3);
    assert_eq!(a.state_hash(), c.state_hash(), "unbroken on 3 threads equals the same");
    // The part's state is hashed: the same run with it cleared differs.
    let mut d = a.w.clone(); d.g22 = ExtG22::default();
    assert_ne!(a.w.state_hash(), d.state_hash());
    println!("R12+ill24+germs22, seed 3, 8 days: {:#018x}", a.state_hash());
    assert_eq!(a.state_hash(), PIN_R12_ILL24_GERMS22_8D, "pinned");
}

#[test]
fn germs22_spreads_food_by_age_and_warmth_and_water_by_use() {
    use germs::{exp_pm, mu, MU_LARDER, T_REF_DC};
    // Warm stock ages faster; at −10 °C and below, not at all.
    assert!(mu(300, MU_LARDER) > mu(T_REF_DC, MU_LARDER) && mu(T_REF_DC, MU_LARDER) > mu(0, MU_LARDER) && mu(-100, MU_LARDER) == 0);
    assert_eq!(exp_pm(0), 1000);
    let mut s = Sim::build(&Spec::new(&format!("{}+ill24+germs22", r12()), 3, 3));
    s.run_days(2, 1);
    let w = &mut s.w;
    // Food: a larder's old moist stock carries more than fresh; dried stock almost nothing.
    let p = (w.made0..w.places.len()).find(|&p| matches!(w.places[p].what, What::Larder(_))).expect("a larder");
    let What::Larder(v) = w.places[p].what else { unreachable!() };
    let v = v as usize;
    w.places[p].amount = 10_000;
    if w.g22.age.len() <= v { w.g22.age.resize(v + 1, 0); w.g22.moist.resize(v + 1, 0); }
    if let Some(d) = w.ext3.dried.get_mut(v) { *d = 0; }
    w.g22.age[v] = 0; let fresh = GERMS.food(w, p);
    w.g22.age[v] = 3 * 256; let old = GERMS.food(w, p);
    if let Some(d) = w.ext3.dried.get_mut(v) { *d = 10_000; }
    let dried = GERMS.food(w, p);
    println!("larder loads: fresh {fresh}, old {old}, dried {dried}");
    assert!(old > 10 * fresh && dried < fresh);
    // Water: a used source carries more than an unused one of its kind; springs flush fastest.
    assert!(germs::die_off_pm(What::Spring) > germs::die_off_pm(What::Reach(0)) && germs::die_off_pm(What::Reach(0)) > germs::die_off_pm(What::Lake(6)) && germs::die_off_pm(What::Lake(6)) > germs::die_off_pm(What::Lake(1)));
    let q = (0..w.places.len()).find(|&q| w.places[q].what.water()).expect("water");
    let before = GERMS.water(w, q);
    let d = w.d24.ill.drinks_now.len().max(q + 1);
    w.d24.ill.drinks_now.resize(d, 0);
    w.d24.ill.drinks_now[q] += 50;
    w.germs_daily();
    assert!(GERMS.water(w, q) > before, "use fouls water");
}

#[test]
fn the_exp_table_never_wraps() {
    // Clamped below 16 ln: the extremes stay positive and ordered.
    let hi = germs::exp_pm(i64::MAX / 2);
    assert!(hi > germs::exp_pm(15 * 256) && hi > 0, "{hi}");
    let lo = germs::exp_pm(-(i64::MAX / 2));
    assert!(lo >= 0 && lo <= 1, "{lo}");
    assert_eq!(germs::exp_pm(0), 1000);
}
