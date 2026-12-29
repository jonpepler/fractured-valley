//! Decision 24 (work order WO21): how villagers die (`wild::vital`). Design: store
//! `research/mind-lab/deaths-2026-12-22/design.md`.

use fv_mind_lab::wild::fixed::roll;
use fv_mind_lab::wild::sim::{expand_mode, Setup, Sim, Spec, FIXES10B, FIXES15, FIXES4, FIXES5, FIXES6, FIXES7, FIXES8, FIXES9D, R_PARTS};
use fv_mind_lab::wild::vital::{self, birth_risk_ppm, mother_day, newborn_day, BIRTH24};
use fv_mind_lab::wild::world::{self, Cause, FAT_SET, LEAN_H, TICK};

const MODE: &str = "once+sight+rh0+cons+free+grow+chores+small+v2+p8+w1";
/// R12 in the small world, the arousal schedule: 24 slots, births every other day.
fn r12() -> String { format!("{MODE}+{R_PARTS}+{FIXES4}+{FIXES5}+arousal2+{FIXES6}+{FIXES7}+{FIXES8}+{FIXES9D}+{FIXES10B}+{FIXES15}+cap24+bfast") }

/// Pinned hashes of decision 24's runs (`hashes::wild_runs`, found by their description).
// (Moved 29 Dec: `herewalk` on by default; lead notes 85v4 and 1joh.)
const PIN_R12_BIRTH24: u64 = 0x527154d5114cd7c8;
const PIN_T3_D24_BIRTH: u64 = 0x231eb23d8a3a894c;
const PIN_R12_ILL24: u64 = 0x3a0270c19b448dda;
const PIN_R12_ACCID24: u64 = 0xf52a41dfa9393bf6;
const PIN_R12_EMIG24: u64 = 0xd2035a7353d8b966;
const PIN_T3_D24: u64 = 0x4553efdd3326bbec;

fn pin(prefix: &str) -> u64 {
    let runs = fv_mind_lab::hashes::wild_runs();
    let hits: Vec<_> = runs.iter().filter(|(d, _)| d.starts_with(prefix)).collect();
    assert_eq!(hits.len(), 1, "one pinned run starts {prefix:?}");
    hits[0].1
}

#[test]
fn decision24_parts_are_pinned_and_named() {
    // The arms are T3-base13 plus parts, and the parts are off unless named.
    let b13 = expand_mode("T3-base13");
    assert_eq!(expand_mode("T3-d24-birth"), format!("{b13}+birth24"));
    assert_eq!(Setup::of(&b13).sw.d24, 0, "off by default");
    assert_eq!(Setup::of(&expand_mode("T3-d24-birth")).sw.d24, BIRTH24);
    // (`birth24` without births does nothing and isn't hashed.)
    assert_eq!(Setup::of(&format!("{MODE}+birth24")).sw.d24, 0);
    let (a, b) = (pin("stand-in world, decision 24: R12 with birth24"), pin("stand-in world, decision 24: trial arm T3-d24-birth"));
    println!("R12+birth24 {a:#018x}; T3-d24-birth {b:#018x}");
    assert_eq!((a, b), (PIN_R12_BIRTH24, PIN_T3_D24_BIRTH));
    let more = [pin("stand-in world, decision 24: R12 with ill24"), pin("stand-in world, decision 24: R12 with accid24"), pin("stand-in world, decision 24: R12 with emig24"), pin("stand-in world, decision 24: trial arm T3-d24 (")];
    assert_eq!(more, [PIN_R12_ILL24, PIN_R12_ACCID24, PIN_R12_EMIG24, PIN_T3_D24]);
    assert_eq!(expand_mode("T3-d24"), format!("{b13}+birth24+ill24+accid24+emig24"));
    // Every part is hashed when on, and apart from the others.
    let all = [a, more[0], more[1], more[2]];
    for x in 0..4 { for y in x + 1..4 { assert_ne!(all[x], all[y]); } }
    // Hashed when on: the same run without the part differs.
    let run = |m: &str| { let mut s = Sim::build(&Spec::new(m, 3, 1)); s.run_days(1, 1); s.state_hash() };
    assert_ne!(run(&r12()), a, "birth24 is hashed when on");
}

#[test]
fn birth_risks_match_their_sources() {
    // (a) The centre: about 1 % a birth for the mother, 4 % for the newborn, at 20–29, fed, with
    //     the usual gap; the factors by age, gap and condition as cited.
    let (y, gap) = (365, 3 * 365);
    assert_eq!(birth_risk_ppm(25 * y, gap, FAT_SET), (10_000, 40_000));
    assert_eq!(birth_risk_ppm(17 * y, gap, FAT_SET), (12_800, 51_200));
    assert_eq!(birth_risk_ppm(42 * y, gap, FAT_SET), (42_400, 169_600));
    assert_eq!(birth_risk_ppm(25 * y, 400, FAT_SET), (25_400, 73_200));
    let lean = 95 * LEAN_H * 3600;
    assert_eq!(birth_risk_ppm(25 * y, gap, lean), (20_000, 72_000));
    // (b) The draws give those rates: over 200,000 births, the mother's within 0.1 point.
    let n = 200_000u64;
    let hits = (0..n).filter(|&u| (roll(7, u, 0, 0xd241, 1_000_000) as i64) < 10_000).count() as i64;
    assert!((hits * 1_000_000 / n as i64 - 10_000).abs() < 1_000, "mother: {hits} of {n}");
    // (c) When the deaths fall: mothers 40 % on the day, none past 42; newborns 40 % by day 1,
    //     75 % by day 7, none past 28.
    let md: Vec<i32> = (0..1000).map(mother_day).collect();
    let nd: Vec<i32> = (0..1000).map(newborn_day).collect();
    assert_eq!(md.iter().filter(|&&d| d == 0).count(), 400);
    assert!(md.iter().all(|&d| (0..=42).contains(&d)) && nd.iter().all(|&d| (0..=28).contains(&d)));
    assert_eq!(nd.iter().filter(|&&d| d <= 1).count(), 400);
    assert_eq!(nd.iter().filter(|&&d| d <= 7).count(), 750);
    assert!(md.windows(2).all(|w| w[0] <= w[1]) && nd.windows(2).all(|w| w[0] <= w[1]));
}

#[test]
fn birth24_kills_by_birth_feeds_infants_only_from_nursing_women_and_keeps_the_books() {
    // R12 + `birth24` in the small world, births every other day, 60 days.
    let mut s = Sim::build(&Spec::new(&format!("{}+birth24", r12()), 3, 2));
    let order: Vec<usize> = (0..s.people()).collect();
    let mut checked = 0;
    for _ in 0..60 * 86_400 / TICK as usize {
        s.step(2, &order);
        // A carer who doesn't nurse gives a child under 6 months nothing; its nursing mother all.
        let w = &mut s.w;
        for i in 0..w.bodies.len() {
            if !w.bodies[i].alive || w.age(i) >= vital::WEANING_START_D { continue; }
            let Some(m) = (0..w.bodies.len()).find(|&m| w.bodies[m].alive && w.ext3.uid[m] == w.ext3.mother[i]) else { continue };
            assert!(w.nursing(m), "a mother of a living infant nurses");
            if let Some(o) = (0..w.bodies.len()).find(|&o| w.bodies[o].alive && w.adult(o) && !w.nursing(o)) {
                let before = w.d24.unmilked;
                assert_eq!((w.milk_share(i, m), w.milk_share(i, o)), (1000, 0));
                w.d24.unmilked = before;
                checked += 1;
            }
        }
    }
    let x = &s.w.ext3;
    let d = &s.w.d24;
    let by = |c: Cause| x.deaths.iter().filter(|r| r.cause as usize == c.ix()).count() as u32;
    println!("birth24, 60 days: births {}, mothers doomed {} (died of birth {}), newborns doomed {} (died {}), unmilked child-ticks {}, gaps cut {}, checked {checked}",
        x.births.len(), d.mothers_doomed, by(Cause::Birth), d.newborns_doomed, by(Cause::Newborn), d.unmilked, d.gaps_cut);
    assert!(x.births.len() >= 3, "births happen");
    assert!(checked > 0);
    // A newborn's death falls within 28 days of its birth, a mother's within 42 of a birth of hers.
    for r in x.deaths.iter().filter(|r| r.cause as usize == Cause::Newborn.ix()) { assert!((0..=28).contains(&r.age), "newborn died at {} days", r.age); }
    for r in x.deaths.iter().filter(|r| r.cause as usize == Cause::Birth.ix()) {
        assert!(x.births.iter().any(|b| b.mother == r.uid && r.day >= b.day && r.day <= b.day + 42), "a mother dies within 42 days of a birth");
    }
    assert!(by(Cause::Birth) <= d.mothers_doomed && by(Cause::Newborn) <= d.newborns_doomed);
    // The books stay exact.
    assert_eq!(s.w.birth_gap(), (0, 0), "what carers gave, children got");
    for (i, b) in s.w.bodies.iter().enumerate() { assert_eq!(b.energy_gap(), 0, "body {i}: energy books"); }
    // A death birth's risks decided falls on its day, with its cause, and is logged.
    let i = (0..s.w.bodies.len()).find(|&i| s.w.bodies[i].alive && !s.w.bodies[i].wanderer && s.w.adult(i)).unwrap();
    let uid = s.w.ext3.uid[i];
    let today = s.w.day() as i32;
    s.w.d24.doom_day[i] = today + 1; s.w.d24.doom_cause[i] = Cause::Birth.ix() as u8;
    while s.w.day() as i32 <= today { assert!(s.w.bodies[i].alive, "not before its day"); s.step(2, &order); }
    for _ in 0..86_400 / TICK as usize { s.step(2, &order); }
    let r = s.w.ext3.deaths.iter().find(|r| r.uid == uid).expect("died and logged");
    assert_eq!((r.cause as usize, r.day as i32), (Cause::Birth.ix(), today + 1));
}

#[test]
fn birth24_resumes_exactly() {
    // A run saved and resumed equals the unbroken run.
    let mode = format!("{}+birth24", r12());
    let mut a = Sim::build(&Spec::new(&mode, 3, 4));
    a.run_days(2, 1);
    let bytes = fv_mind_lab::wild::save::save(&mut a, &[]);
    let mut b = fv_mind_lab::wild::save::load(&bytes).expect("loads").sim;
    a.run_days(2, 1); b.run_days(2, 1);
    assert_eq!(a.state_hash(), b.state_hash());
    assert!(a.w.d24 != Default::default(), "the part's state is kept");
}

#[test]
fn ill24_follows_its_routes_courses_and_books() {
    use fv_mind_lab::wild::vital::{bg_cond_factor, bg_ppb_day, ill_age_factor, ill_cond_factor, Loads, CONTACT, LOADS, SHED_D};
    // (a) The background is 30 % of the forager illness hazard: infants about 52 per 1,000 a year.
    assert_eq!(bg_ppb_day(0), 266 * 653 * 300 / 365);
    assert!(bg_ppb_day(30 * 365) < bg_ppb_day(2 * 365) && bg_ppb_day(2 * 365) < bg_ppb_day(100));
    // Adults take Gurven and Kaplan's adult illness shares, 60.5 % at 15–59 and 54.6 % from 60.
    assert_eq!((bg_ppb_day(30 * 365), bg_ppb_day(65 * 365)), (13 * 605 * 300 / 365, 13 * 546 * 300 / 365));
    assert_eq!((ill_age_factor(100), ill_age_factor(30 * 365), ill_age_factor(70 * 365)), (16_000, 1500, 5000));
    assert_eq!(ill_cond_factor(FAT_SET, 1000), 1000);
    assert_eq!(ill_cond_factor(95 * LEAN_H * 3600, 1000), 3000);
    // The background counts only thinness beyond the foragers' usual: ×1 from halfway between lean
    // and the set point up, ×3 at lean.
    let (lean, set) = (95 * LEAN_H * 3600, FAT_SET);
    assert_eq!((bg_cond_factor(set, 1000), bg_cond_factor((lean + set) / 2, 1000), bg_cond_factor(lean, 1000)), (1000, 1000, 3000));
    // (b) In a run (R12 + `ill24`): a contact case sheds to those near it, burns its fever through
    //     the books, and recovers with immunity; the water stand-in ranks springs cleanest.
    let mut s = Sim::build(&Spec::new(&format!("{}+ill24", r12()), 3, 2));
    let order: Vec<usize> = (0..s.people()).collect();
    for _ in 0..86_400 / TICK as usize { s.step(2, &order); }
    let w = &s.w;
    let load = |pred: &dyn Fn(&fv_mind_lab::wild::world::What) -> bool| (0..w.places.len()).filter(|&p| pred(&w.places[p].what)).map(|p| LOADS.water(w, p)).min();
    use fv_mind_lab::wild::world::What;
    if let (Some(a), Some(b)) = (load(&|q| matches!(q, What::Spring)), load(&|q| matches!(q, What::Lake(n) if *n < 6))) { assert!(a < b, "a spring is cleaner than a pond: {a} against {b}"); }
    let i = (0..s.w.bodies.len()).find(|&i| s.w.bodies[i].alive && !s.w.bodies[i].wanderer && s.w.adult(i)).unwrap();
    let today = s.w.day() as i32;
    { let x = &mut s.w.d24.ill; x.sick[i] = CONTACT as u8 + 1; x.since[i] = today; x.until[i] = today + 3; }
    let (burnt0, exp0) = (s.w.bodies[i].burnt_j, s.w.d24.ill.exposures[CONTACT]);
    for _ in 0..5 * 86_400 / TICK as usize { s.step(2, &order); }
    let x = &s.w.d24.ill;
    println!("ill24: contact exposures {} -> {}, cases {:?}, exposures {:?}", exp0, x.exposures[CONTACT], x.cases, x.exposures);
    assert!(x.exposures[CONTACT] > exp0, "those near a contact case are exposed");
    assert!(SHED_D > 3);
    if s.w.bodies[i].alive {
        assert!(s.w.bodies[i].burnt_j > burnt0);
        assert_eq!(x.sick[i], 0, "recovered after its course");
        assert!(x.immune[4 * i + CONTACT] > today + 3, "with immunity");
    }
    assert!(x.exposures[0] > 0 && x.exposures[1] > 0, "drinks and meals are exposures");
    for (k, b) in s.w.bodies.iter().enumerate() { assert_eq!(b.energy_gap(), 0, "body {k}: energy books"); assert_eq!(b.water_gap(), 0, "body {k}: water books"); }
    assert_eq!(s.w.birth_gap(), (0, 0));
}

#[test]
fn ill24_dose_response_is_one_minus_exp_in_integers() {
    use fv_mind_lab::wild::vital::{one_minus_exp_ppm, INFECT_PPM, INFECT_R_MICRO};
    // One reference dose gives each route's per-dose chance.
    for k in 0..4 { assert!((one_minus_exp_ppm(INFECT_R_MICRO[k]) - INFECT_PPM[k]).abs() <= 1, "route {k}"); }
    // 1 − e⁻¹, 1 − e⁻⁰·⁵, 1 − e⁻⁵, and the ends.
    assert!((one_minus_exp_ppm(1_000_000) - 632_121).abs() <= 1);
    assert!((one_minus_exp_ppm(500_000) - 393_469).abs() <= 1);
    assert!((one_minus_exp_ppm(5_000_000) - 993_262).abs() <= 1);
    assert_eq!((one_minus_exp_ppm(0), one_minus_exp_ppm(-5), one_minus_exp_ppm(100_000_000)), (0, 0, 1_000_000));
    let mut last = 0;
    for x in (0..20_000_000).step_by(997) { let y = one_minus_exp_ppm(x); assert!(y >= last, "rises at {x}"); last = y; }
}

#[test]
fn ill24_counts_wounds_gone_bad_by_their_source() {
    use fv_mind_lab::wild::vital::{WOUND, WS_OTHER, WS_PREDATOR, WS_VIOLENCE};
    let mut s = Sim::build(&Spec::new(&format!("{}+ill24", r12()), 3, 2));
    let order: Vec<usize> = (0..s.people()).collect();
    let before = s.w.d24.ill.clone();
    // Fight wounds (as the aggression work calls it) on everyone, filthy, each tick until some go bad.
    let mut n = 0;
    while s.w.d24.ill.wound_cases[WS_VIOLENCE as usize] == before.wound_cases[WS_VIOLENCE as usize] && n < 2000 {
        for i in 0..s.w.bodies.len() { if s.w.bodies[i].alive { s.w.bodies[i].dirt = 1000; s.w.ill_wound(i, WS_VIOLENCE); } }
        s.step(2, &order);
        n += 1;
    }
    let x = &s.w.d24.ill;
    println!("ill24 wounds: {n} ticks; cases by source {:?}, wound cases {}", x.wound_cases, x.cases[WOUND]);
    assert!(x.wound_cases[WS_VIOLENCE as usize] > before.wound_cases[WS_VIOLENCE as usize], "fight wounds go bad");
    // Every wound case is counted under its source, and no wound death outruns its cases.
    assert_eq!(x.wound_cases.iter().sum::<u32>(), x.cases[WOUND]);
    for k in 0..4 { assert!(x.wound_deaths[k] <= x.wound_cases[k]); }
    assert!(x.wound_src.iter().all(|&w| w <= WS_OTHER));
    let _ = WS_PREDATOR;
    // Off, the hook does nothing.
    let mut s = Sim::build(&Spec::new(&r12(), 3, 2));
    s.w.ill_wound(0, WS_VIOLENCE);
    assert_eq!(s.w.d24.ill, Default::default());
}

#[test]
fn accid24_exposure_follows_acts_and_kills_by_accident() {
    use fv_mind_lab::wild::vital::{acc_age_factor, ACC_PPB_H, ACC_FAR, ACC_NEAR};
    assert!(ACC_PPB_H[ACC_FAR] > ACC_PPB_H[ACC_NEAR]);
    assert_eq!((acc_age_factor(5 * 365), acc_age_factor(30 * 365)), (2000, 1000));
    let mut s = Sim::build(&Spec::new(&format!("{}+accid24", r12()), 3, 2));
    let order: Vec<usize> = (0..s.people()).collect();
    for _ in 0..86_400 / TICK as usize { s.step(2, &order); }
    let walked = s.w.d24.accid.ticks[ACC_NEAR] + s.w.d24.accid.ticks[ACC_FAR];
    println!("accid24: exposure ticks by kind {:?}", s.w.d24.accid.ticks);
    assert!(walked > 0, "walking is exposure");
    // A day's exposure of certainty kills, by accident, at the day's reckoning.
    let i = (0..s.w.bodies.len()).find(|&i| s.w.bodies[i].alive && !s.w.bodies[i].wanderer && s.w.adult(i)).unwrap();
    let uid = s.w.ext3.uid[i];
    s.w.d24.accid.risk_ppb[i] = 2_000_000_000;
    for _ in 0..86_400 / TICK as usize { s.step(2, &order); }
    let r = s.w.ext3.deaths.iter().find(|r| r.uid == uid).expect("died and logged");
    assert_eq!(r.cause as usize, Cause::Accident.ix());
    // Every accident death is counted as a carried infant's or another's.
    let a = &s.w.d24.accid;
    let n = s.w.ext3.deaths.iter().filter(|r| r.cause as usize == Cause::Accident.ix()).count() as u32;
    assert_eq!(a.infant_deaths + a.other_deaths, n);
    assert!(a.other_deaths >= 1);
}

#[test]
fn emig24_frees_slots_and_logs_leavers_apart_from_deaths() {
    use fv_mind_lab::wild::vital::{EMIG_FROM, EMIG_TO};
    use fv_mind_lab::wild::world::DAY_S;
    // A world full from the start (17 slots, 17 founders): the young may go. The leaving rule is
    // run alone over 3,000 days, as the daily rules would.
    let mut s = Sim::build(&Spec::new(&format!("{}+emig24+cap17", r12()), 3, 2));
    assert!(s.w.free_slot().is_none(), "full");
    for _ in 0..3000 { s.w.t += DAY_S; s.w.emig_daily(); }
    let left = s.w.d24.left.clone();
    println!("emig24: left {:?}", left.iter().map(|r| (r.day, r.age / 365, r.village)).collect::<Vec<_>>());
    assert!(!left.is_empty(), "some leave a full world");
    for r in &left {
        assert!((EMIG_FROM..EMIG_TO).contains(&r.age));
        assert!(!s.w.ext3.deaths.iter().any(|d| d.uid == r.uid), "left is not a death");
        let b = &s.w.bodies[r.slot as usize];
        assert!(!b.alive && b.died.is_none(), "gone, and its slot free");
    }
    assert_eq!(s.w.free_slot(), Some(left.iter().map(|r| r.slot as usize).min().unwrap()));
}

#[test]
fn decision24_all_parts_resume_exactly_on_any_threads() {
    let mode = format!("{}+birth24+ill24+accid24+emig24", r12());
    let mut a = Sim::build(&Spec::new(&mode, 3, 4));
    a.run_days(3, 1);
    let bytes = fv_mind_lab::wild::save::save(&mut a, &[]);
    let mut b = fv_mind_lab::wild::save::load(&bytes).expect("loads").sim;
    a.run_days(3, 1); b.run_days(3, 4);
    assert_eq!(a.state_hash(), b.state_hash(), "resumed on 4 threads equals unbroken on 1");
    let mut c = Sim::build(&Spec::new(&mode, 3, 6));
    c.run_days(6, 2);
    assert_eq!(a.state_hash(), c.state_hash(), "unbroken on 2 threads equals the same");
}

#[test]
fn decision24_distance_rules_fire_just_inside_their_metres_and_not_beyond() {
    use fv_mind_lab::wild::vital::{by_hearth, Metres, FAR_M, HEARTH_NEAR_M, NEAR_M, NOTICE_M};
    use fv_mind_lab::wild::world::{World, REACH};
    // Positions are in metres (reach 25 m), and so are the ranges: rounds 1–6 read them as mm.
    assert_eq!(REACH.get(), 25);
    assert_eq!((NEAR_M, NOTICE_M, FAR_M, HEARTH_NEAR_M), (Metres(15), Metres(100), Metres(1_000), Metres(10)));
    let mut s = Sim::build(&Spec::new(&format!("{}+ill24+accid24", r12()), 3, 1));
    let w = &mut s.w;
    let folk: Vec<usize> = (0..w.bodies.len()).filter(|&i| w.bodies[i].alive && !w.bodies[i].wanderer).collect();
    let (a, b) = (folk[0], folk[1]);
    fn put(w: &mut World, j: usize, x: i32, y: i32) { w.bodies[j].x = x; w.bodies[j].y = y; }
    let (x0, y0) = (w.bodies[a].x, w.bodies[a].y);
    // Contact: 15 m of one who sheds, along either axis; not 16 m, and never a kilometre.
    for (dx, dy, near) in [(15, 0, true), (16, 0, false), (0, -15, true), (0, -16, false), (1_000, 0, false)] {
        put(w, b, x0 + dx, y0 + dy);
        assert_eq!(w.contact_near(a, b), near, "contact at ({dx}, {dy}) m");
    }
    // Noticing a case: 100 m; not 101 m.
    for (dx, near) in [(100, true), (101, false), (15_000, false)] {
        put(w, b, x0 + dx, y0);
        assert_eq!(w.notice_near(a, b), near, "noticing at {dx} m");
    }
    // Away from home: beyond 1,000 m of the hut; a wanderer always is.
    let hut = w.places[w.huts[w.bodies[a].village as usize].0].clone();
    for (dx, far) in [(0, false), (1_000, false), (1_001, true), (5_000, true)] {
        put(w, a, hut.x + dx, hut.y);
        assert_eq!(w.far_from_home(a), far, "{dx} m from the hut");
    }
    put(w, a, hut.x, hut.y);
    w.bodies[a].wanderer = true;
    assert!(w.far_from_home(a), "a wanderer is away from home");
    // A small child by a burning hearth: 10 m (the world's arrival distance); not 11 m.
    let h = [(hut.x, hut.y)];
    assert!(by_hearth(hut.x + 10, hut.y, &h) && by_hearth(hut.x, hut.y - 10, &h));
    assert!(!by_hearth(hut.x + 11, hut.y, &h) && !by_hearth(hut.x + 10_000, hut.y, &h));
}

#[test]
fn a_missed_feed_is_felt_within_hours() {
    // `kidgut`: felt hunger of a child fed to half its store (as its carer keeps it) and then
    // given nothing, by the hours at rest since, at four ages; and with the switch off. The hours
    // to the strongest hunger are ours (`kid_gut_h`), but for the newborn's few-hour feeds (CDC).
    let day = 86_400i64;
    let hunger = |on: bool, age: i32, hours: i64| {
        let mut s = Sim::build(&Spec::new(&format!("{}{}", r12(), if on { "+kidgut" } else { "" }), 3, 1));
        assert_eq!(s.setup.sw.kidgut, on);
        let w = &mut s.w;
        w.ext3.born[0] = w.day() as i32 - age;
        w.bodies[0].fed = world::FED_CAP / 2 - world::REST_BURN_W * w.size(0) * hours * 3600 / 1000;
        1000 - w.fed_felt(0)
    };
    for (what, age) in [("newborn", 0), ("one year", 365), ("five", 5 * 365), ("adult", 25 * 365)] {
        let h = |on| [0, 3, 6, 12, 24, 46].map(|t| hunger(on, age, t));
        println!("{what}: hours 0, 3, 6, 12, 24, 46: before {:?}, with kidgut {:?}", h(false), h(true));
    }
    assert!(hunger(false, 0, day / 3600) < 530, "before: a day unfed was hardly felt");
    assert!((500..=501).contains(&hunger(true, 0, 0)), "fed, as before");
    assert!(hunger(true, 0, 3) >= 600 && hunger(true, 0, 12) >= 995, "a missed feed is felt, four are felt fully");
    for t in [0, 6, 24, 46] {
        assert_eq!(hunger(true, 25 * 365, t), hunger(false, 25 * 365, t), "an adult's is unchanged");
        assert!(hunger(true, 0, t) >= hunger(true, 5 * 365, t) && hunger(true, 5 * 365, t) >= hunger(true, 25 * 365, t) - 2, "the younger, the sooner");
    }
    // Starving never blunts it: an empty store is the strongest hunger at every age.
    for age in [0, 365, 5 * 365, 25 * 365] {
        let mut s = Sim::build(&Spec::new(&format!("{}+kidgut", r12()), 3, 1));
        s.w.ext3.born[0] = s.w.day() as i32 - age;
        s.w.bodies[0].fed = 0;
        for fat in [16_000_000, 1_000, 0] { s.w.bodies[0].fat = fat; assert_eq!(s.w.fed_felt(0), 0); }
    }
    // Hashed when on, and nothing without children.
    let run = |m: &str| { let mut s = Sim::build(&Spec::new(m, 3, 1)); s.run_days(1, 1); s.state_hash() };
    assert_ne!(run(&format!("{}+kidgut", r12())), run(&r12()));
    assert!(!Setup::of(&format!("{MODE}+kidgut")).sw.kidgut);
}
