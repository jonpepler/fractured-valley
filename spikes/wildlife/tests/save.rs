//! Checkpoints: a saved sim loads to the same state, a run resumed from a checkpoint ends where the
//! unbroken run does, and damaged files are refused.

use fv_wildlife::drivers::Grazer;
use fv_wildlife::save::{self, Section};
use fv_wildlife::sim::Sim;
use fv_wildlife::species::*;
use fv_wildlife::units::*;

fn founders(s: &mut Sim) {
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let mut k = 0u32;
    for (sp, n) in [(ROE_I, 12u32), (HARE_I, 20), (FOX_I, 4), (TIT_I, 20)] {
        for j in 0..n {
            k += 1;
            let x = (k as i64 * 7919 % w as i64) as i32; let y = (k as i64 * 104_729 % h as i64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].family.mature_d + 100, x, y);
        }
    }
    s.close_books();
}

fn start(seed: u64, open_edge: bool) -> Sim {
    let mut s = Sim::new(seed, 120, 120);
    s.sw.open_edge = open_edge;
    founders(&mut s);
    s
}

fn days(s: &mut Sim, n: u32) {
    let mut b = Grazer;
    for _ in 0..n * DAY { s.step(&mut b); }
}

#[test]
fn round_trip_is_exact() {
    let mut s = start(3, false);
    days(&mut s, 5);
    // Mid-day, so intents, guts and moves are not at rest.
    let mut b = Grazer;
    for _ in 0..DAY / 2 + 17 { s.step(&mut b); }
    let x = save::save(&s);
    let l = save::load(&x).expect("loads");
    assert_eq!(l.state_hash(), s.state_hash());
    assert_eq!(save::save(&l), x, "save(load(x)) == x");
    assert_eq!(l.mass_gap(), 0);
    assert_eq!(l.energy_gap(), 0);
}

fn resume_equals_unbroken(seed: u64, open_edge: bool) {
    let (n, k) = (60, 23);
    let mut unbroken = start(seed, open_edge);
    days(&mut unbroken, n);

    let mut first = start(seed, open_edge);
    days(&mut first, k);
    let bytes = save::save(&first);
    drop(first);
    let mut resumed = save::load(&bytes).expect("loads");
    days(&mut resumed, n - k);

    assert_eq!(resumed.tick, unbroken.tick);
    assert_eq!(resumed.state_hash(), unbroken.state_hash(), "resumed run differs (open_edge {open_edge})");
    assert_eq!(save::save(&resumed), save::save(&unbroken));
    assert_eq!(resumed.mass_gap(), 0);
    assert_eq!(resumed.energy_gap(), 0);
}

#[test]
fn resume_equals_unbroken_closed_edge() { resume_equals_unbroken(11, false); }

#[test]
fn resume_equals_unbroken_open_edge() {
    resume_equals_unbroken(12, true);
}

/// The valley holds searched-out shares (`world::Searched`): they are saved
/// exactly, mid-day, and a resumed run ends where the unbroken one does.
#[test]
fn searched_tiles_round_trip() {
    let mut s = start(4, false);
    days(&mut s, 3);
    let mut b = Grazer;
    for _ in 0..DAY / 2 + 17 { s.step(&mut b); }
    assert!(s.valley.searched.iter().any(|x| x.s.iter().any(|&v| v > 0)), "tiles were searched");
    let x = save::save(&s);
    let l = save::load(&x).expect("loads");
    assert_eq!(l.valley.searched, s.valley.searched);
    assert_eq!(l.state_hash(), s.state_hash());
    assert_eq!(save::save(&l), x, "save(load(x)) == x");
    resume_equals_unbroken(13, true);
}

#[test]
fn damaged_files_are_refused() {
    let mut s = start(5, true);
    days(&mut s, 2);
    let x = save::save(&s);
    assert!(save::load(&x).is_ok());
    // Every byte flipped somewhere along the file (a stride keeps this quick), and the last ones.
    let mut at: Vec<usize> = (0..x.len()).step_by(977).collect();
    at.extend(x.len() - 20..x.len());
    for i in at {
        let mut y = x.clone(); y[i] ^= 0x40;
        assert!(save::load(&y).is_err(), "flipped byte {i} accepted");
    }
    // Truncated anywhere, or with bytes added.
    for cut in [0, 7, 8, 16, 40, x.len() / 2, x.len() - 9, x.len() - 1] {
        assert!(save::load(&x[..cut]).is_err(), "truncated at {cut} accepted");
    }
    let mut longer = x.clone(); longer.push(0);
    assert!(save::load(&longer).is_err());
    // Wrong magic or version, even with a good check word.
    let reseal = |mut y: Vec<u8>| { let n = y.len() - 8; let c = save::check_word(&y[..n]); y[n..].copy_from_slice(&c.to_le_bytes()); y };
    let mut y = x.clone(); y[7] = b'2';
    assert!(save::load(&reseal(y)).err().unwrap().contains("magic"));
    let mut y = x.clone(); y[8] = 99;
    assert!(save::load(&reseal(y)).err().unwrap().contains("version"));
    // A changed field with a good check word is caught by the state hash.
    let mut y = x.clone(); let i = x.len() / 2; y[i] ^= 1;
    assert!(save::load(&reseal(y)).is_err());
}

#[test]
fn extra_sections_round_trip() {
    let mut s = start(9, false);
    days(&mut s, 1);
    let extra = vec![Section { tag: *b"BRN1", data: vec![1, 2, 3, 4, 5] }];
    let x = save::save_with(&s, &extra);
    let (l, got) = save::load_with(&x).expect("loads");
    assert_eq!(got, extra);
    assert_eq!(l.state_hash(), s.state_hash());
    assert!(save::load(&x).is_err(), "plain load refuses sections it would drop");
}

// ---- runs with minds (BRN1) ----

use fv_wildlife::brain::MindBrain;

fn mind_start(seed: u64, trials: &[&str]) -> (Sim, MindBrain) {
    let mut s = Sim::new(seed, 60, 60);
    s.sw.open_edge = true;
    let (w, h) = (s.valley.width_cm(), s.valley.height_cm());
    let mut k = 0u64;
    for (sp, n) in [(ROE_I, 4u32), (HARE_I, 4), (FOX_I, 2), (TIT_I, 4)] {
        for j in 0..n {
            k += 1;
            let x = (fv_mind_lab::rng::hash(seed, k, 1, 0xf0) % w as u64) as i32;
            let y = (fv_mind_lab::rng::hash(seed, k, 2, 0xf0) % h as u64) as i32;
            s.place(sp, j % 2 == 0, ALL[sp as usize].family.mature_d + 100, x, y);
        }
    }
    s.close_books();
    if trials.contains(&"coverground") { s.sw.cover = fv_wildlife::cover::Cover::new(10, 23, true, false); }
    let mut b = trials.iter().fold(MindBrain::new(), |b, t| b.trial(t));
    b.adopt(&s);
    (s, b)
}

fn mind_days(s: &mut Sim, b: &mut MindBrain, n: u32) { for _ in 0..n * DAY { s.step(b); } }

#[test]
fn run_with_minds_resumes_exactly() { minds_resume(21, &[]); }

/// Another valley: searched-out tiles, remembered rates, feeding grounds and searches too.
#[test]
fn another_run_with_minds_resumes_exactly() { minds_resume(23, &[]); }

/// So does a trial: its switches are saved, and when each animal found a place empty and how long it holds that against the place.
#[test]
fn a_run_with_minds_that_forage_from_hunger_resumes_exactly() { minds_resume(23, &["foodedible", "emptyfade", "harmwalk", "starveawake"]); }

/// And where minds choose for themselves where to look for food: the grounds each knows are saved.
#[test]
fn a_run_with_minds_that_look_for_new_ground_resumes_exactly() { minds_resume(23, &["thinfood", "newground"]); }

/// And foxes that hunt by covering ground: the world's switch, and in each mind the leg it walks and its last few.
#[test]
fn a_run_with_foxes_that_cover_ground_resumes_exactly() { minds_resume(23, &["coverground"]); }

/// And animals under the villagers' law of sleep: which one, and each one's need for sleep.
#[test]
fn a_run_under_the_law_of_sleep_resumes_exactly() { minds_resume(23, &["sleepmice"]); minds_resume(23, &["sleeppeople"]); }

/// And animals that never give up the place of something they are looking at.
#[test]
fn a_run_whose_animals_keep_what_they_see_resumes_exactly() { minds_resume(23, &["keepseen"]); }

/// The law of sleep is one of three, and no need for sleep is over the most there is: a save that says otherwise is refused, and says why.
#[test]
fn a_save_with_an_impossible_sleep_is_refused() {
    let (mut s, mut b) = mind_start(24, &["sleepmice"]);
    for _ in 0..DAY / 2 { s.step(&mut b); }
    let refused = |data: Vec<u8>| save::load_run(&save::save_with(&s, &[Section { tag: *b"BRN1", data }])).err().expect("refused");
    let good = save::brain_bytes(&b);
    let mut c = fv_mind_lab::long::ck::Cx::reader(good.clone());
    c.v(0); c.v(0);
    let at = c.pos + 8;
    assert_eq!(good[at], 2, "(1 is written as 2) the mice's");
    for k in [6u8, 1, 126] { let mut x = good.clone(); x[at] = k; let e = refused(x); assert!(e.contains("unknown law of sleep"), "{e}"); }
    let i = b.minds.iter().position(|w| s.animals[s.index_of(w.id).unwrap()].sp == HARE_I).unwrap();
    for need in [1_000_001, u32::MAX] { b.minds[i].awake = need; let e = refused(save::brain_bytes(&b)); assert!(e.contains("needs more sleep than there is"), "{e}"); }
}

#[test]
fn a_run_whose_roe_and_hares_take_fright_resumes_exactly() { minds_resume(23, &["fright"]); }

/// A game saved in the middle of a day with matings, births and deaths in it carries on to the end of the next as it would have unsaved:
/// nothing kept during the day is remade on loading from less than it was made from.
#[test]
fn a_run_saved_on_a_day_of_matings_births_and_deaths_resumes_exactly() {
    let (mut s, mut b) = mind_start(24, &[]);
    mind_days(&mut s, &mut b, 3);
    let day = s.tick;
    // One doe hare mates at midnight (her young are due from day 45 on); the other, the roe and the vixen give birth in the morning; a great tit starves.
    let first = s.animals.iter().position(|a| a.sp == HARE_I && a.female).unwrap();
    for (i, a) in s.animals.iter_mut().enumerate().filter(|(_, a)| a.female && a.sp != TIT_I) {
        if i == first { a.fat = ALL[HARE_I as usize].body.fat_max_mg; } else { a.preg_n = 2; a.preg_due = day + DAY / 4; }
    }
    { let a = s.animals.iter_mut().find(|a| a.sp == TIT_I).unwrap(); a.fat = 0; a.lean = a.lean_peak / 4; }
    let dead = |s: &Sim| s.stats.deaths.iter().flatten().sum::<u32>();
    let before = dead(&s);
    for _ in 0..DAY / 4 + 40 { s.step(&mut b); }
    assert!(s.animals.iter().any(|a| a.sp == HARE_I && a.preg_n > 0), "a hare mated");
    for sp in [ROE_I, HARE_I, FOX_I] { assert!(s.stats.births[sp as usize] > 0, "{} gave birth", ALL[sp as usize].name); }
    assert!(dead(&s) > before, "one died");
    for (i, a) in s.animals.iter().enumerate() { assert!(a.sp == TIT_I || s.nest_of(i).is_none(), "{} {} has no nest", ALL[a.sp as usize].name, a.id); }
    let (mut r, mut rb) = save::load_run(&save::save_run(&s, &b)).expect("loads");
    while s.tick < day + 2 * DAY { s.step(&mut b); r.step(&mut rb); }
    assert_eq!(r.state_hash(), s.state_hash(), "resumed sim differs");
    assert_eq!(save::minds_hash(&rb), save::minds_hash(&b), "resumed minds differ");
}

/// A whole valley, four days with births in each, saved and loaded nine times at odd hours: every copy carries on to the end of the next day as the
/// valley itself does. (One of 26 such saves parted in January 2027, over a list remade on loading from birds alone.) Each night, `slow-tests.yml`.
#[test]
#[ignore = "a whole valley, about two minutes: each night (slow-tests.yml)"]
fn a_valley_saved_over_and_over_through_days_of_births_carries_on_the_same() {
    let (mut s, mut b) = fv_wildlife::drivers::gate_valley(5, 200, fv_wildlife::climate::Winter::Lyneham, MindBrain::new());
    let (start, days, every) = (s.tick, 4, DAY * 10 / 24 - 53);
    for (k, a) in s.animals.iter_mut().filter(|a| a.female).enumerate() { a.preg_n = 2; a.preg_due = start + DAY / 8 + k as u32 * (days * DAY) / 54; }
    let (mut beside, mut saves, mut parted) = (vec![], 0, vec![]);
    while s.tick < start + (days + 2) * DAY {
        let t = s.tick - start;
        if t > 0 && t < days * DAY && t % every == 0 {
            let (r, rb) = save::load_run(&save::save_run(&s, &b)).expect("loads");
            beside.push((t, r, rb)); saves += 1;
        }
        s.step(&mut b);
        for (_, r, rb) in &mut beside { r.step(rb); }
        if s.tick % DAY == 0 {
            let h = (s.state_hash(), save::minds_hash(&b));
            beside.retain(|(at, r, rb)| {
                let same = (r.state_hash(), save::minds_hash(rb)) == h;
                if !same { parted.push(*at); }
                same && s.tick - start - at < DAY
            });
        }
    }
    eprintln!("{saves} saves, births {:?}, deaths {:?}", s.stats.births, s.stats.deaths);
    assert!(saves >= 9 && s.stats.births.iter().all(|&n| n > 0), "{saves} saves, births {:?}", s.stats.births);
    assert!(parted.is_empty(), "saves at ticks {parted:?} carried on differently");
}
fn minds_resume(seed: u64, trials: &[&str]) {
    let (total, at) = (20, 7);
    let t0 = std::time::Instant::now();
    let (mut s, mut b) = mind_start(seed, trials);
    mind_days(&mut s, &mut b, at);
    // Mid-day too, so meals, walks and buffered senses are under way.
    for _ in 0..DAY / 3 + 11 { s.step(&mut b); }
    let x = save::save_run(&s, &b);
    let t_save = std::time::Instant::now();
    let (mut r, mut rb) = save::load_run(&x).expect("loads");
    let load_s = t_save.elapsed().as_secs_f64();
    assert_eq!(r.state_hash(), s.state_hash());
    assert_eq!(save::minds_hash(&rb), save::minds_hash(&b));
    assert_eq!(rb.differs(), b.differs());
    assert_eq!(save::save_run(&r, &rb), x, "save(load(x)) == x");

    // The unbroken run goes on; the loaded one goes on beside it.
    let rest = fv_wildlife::sim::EPOCH + total * DAY - s.tick;
    for _ in 0..rest { s.step(&mut b); r.step(&mut rb); }
    assert_eq!(r.tick, s.tick);
    assert_eq!(r.day(), total);
    assert!(b.thinks > 0 && !b.minds.is_empty(), "minds ran");
    assert_eq!(r.state_hash(), s.state_hash(), "resumed sim differs");
    assert_eq!(save::minds_hash(&rb), save::minds_hash(&b), "resumed minds differ");
    assert_eq!((rb.thinks, rb.idles, rb.nights), (b.thinks, b.idles, b.nights));
    assert_eq!(save::save_run(&r, &rb), save::save_run(&s, &b));
    assert_eq!(r.mass_gap(), 0);
    eprintln!("minds {} checkpoint {} bytes, load {:.3}s, whole test {:.1}s", b.minds.len(), x.len(), load_s, t0.elapsed().as_secs_f64());
}

#[test]
fn damaged_brain_sections_are_refused() {
    let (mut s, mut b) = mind_start(22, &[]);
    mind_days(&mut s, &mut b, 1);
    let x = save::save_run(&s, &b);
    assert!(save::load_run(&x).is_ok());
    assert!(save::load(&x).is_err(), "a plain load won't drop the minds");
    let (_, extra) = save::load_with(&x).unwrap();
    let data = &extra[0].data;
    // Cut short, or a byte more: refused, never a panic.
    for cut in [0, 1, data.len() / 3, data.len() / 2, data.len() - 1] {
        let y = save::save_with(&s, &[Section { tag: *b"BRN1", data: data[..cut].to_vec() }]);
        assert!(save::load_run(&y).is_err(), "brain cut at {cut} accepted");
    }
    let mut longer = data.clone(); longer.push(0);
    assert!(save::load_run(&save::save_with(&s, &[Section { tag: *b"BRN1", data: longer }])).is_err());
    // No brain section, or another tag.
    assert!(save::load_run(&save::save(&s)).is_err());
    assert!(save::load_run(&save::save_with(&s, &[Section { tag: *b"BRN2", data: data.clone() }])).is_err());
}

/// The minds' own bytes damaged, one at a time, and the file's check made good again, as someone who means harm would: refused, or
/// read and lived with. (By hand, for the long run: `CASES=100000`.)
#[test]
fn a_damaged_mind_is_refused_or_lived_with() {
    let mut s = Sim::new(5, 48, 48);
    let c = s.valley.width_cm() / 2;
    for sp in 0..fv_wildlife::species::N as u8 { s.place(sp, true, 700, c, c); s.place(sp, false, 700, c + 3_000, c); }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    mind_days(&mut s, &mut b, 1);
    let good = save::brain_bytes(&b);
    let (mut refused, mut lived) = (0, 0);
    for k in 0..std::env::var("CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(4_000u64) {
        let r = |j| fv_mind_lab::rng::hash(5, k, j, 0x018a);
        let mut x = good.clone();
        let at = 4 + (r(0) % (x.len() as u64 - 4)) as usize;
        x[at] = [r(1) as u8, 0x7f, x[at] ^ 1, x[at] ^ 2][(r(2) % 4) as usize];
        match save::load_run(&save::save_with(&s, &[Section { tag: *b"BRN1", data: x }])) {
            Err(_) => refused += 1,
            Ok((mut s, mut b)) => { lived += 1; for _ in 0..40 { s.step(&mut b); } }
        }
    }
    println!("{refused} refused, {lived} lived with");
    assert!(refused > 0 && lived > 0);
}

/// A save from another format says which it is and which this version reads. And the format number goes up when what a mind saves changes:
/// if this length differs, raise `save::BRAIN_FORMAT` (with a line on what is new) and set both numbers here.
#[test]
fn the_save_format_is_named_and_goes_up_with_the_layout() {
    let mut s = Sim::new(5, 24, 24);
    let c = s.valley.width_cm() / 2;
    for sp in 0..fv_wildlife::species::N as u8 { s.place(sp, true, 700, c, c); }
    s.close_books();
    let mut b = MindBrain::new();
    b.adopt(&s);
    let data = save::brain_bytes(&b);
    assert_eq!((save::BRAIN_FORMAT, data.len()), (20, 1456), "what a mind saves has changed: raise the format number");
    // (The format is the section's first number, a zig-zag varint: one byte while it is under 64.)
    assert_eq!(data[0] as i64, save::BRAIN_FORMAT * 2);
    let mut old = data.clone();
    old[0] = 9 * 2;
    let e = save::load_run(&save::save_with(&s, &[Section { tag: *b"BRN1", data: old }])).err().expect("an older format is refused");
    assert!(e.contains("format 9") && e.contains(&format!("only formats {} to {}", save::BRAIN_FORMAT_OLDEST, save::BRAIN_FORMAT)), "{e}");
}

/// A save from before the later foraging switches (formats 13 to 19) opens as the same run, with those switches off, and a cut one is refused.
#[test]
fn a_save_from_before_the_later_foraging_trials_still_opens() {
    let (mut s, mut b) = mind_start(24, &["harmwalk"]);
    for _ in 0..DAY / 2 { s.step(&mut b); }
    let now = save::brain_bytes(&b);
    // Format 20 is: the format, the length, whether ranges are bounded, ten switches, the rest, and so was 19. 18 had nine, 17 eight, 16 seven, 15 six, 14 four, 13 three.
    let mut c = fv_mind_lab::long::ck::Cx::reader(now.clone());
    assert_eq!((c.v(0), c.v(0) as usize), (20, now.len() - c.pos));
    let at = c.pos;
    assert_eq!(now[at..at + 11], [2, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0], "(a yes is written as 2) bounded, then foodedible, emptyfade, harmwalk, starveawake, thinfood, newground, coverground, the law of sleep, keepseen, fright");
    let with = |data: Vec<u8>| save::load_run(&save::save_with(&s, &[Section { tag: *b"BRN1", data }]));
    // (A switch neither on nor off is refused, and says why: the last, `fright`.)
    for k in [1u8, 4, 126] { let mut x = now.clone(); x[at + 10] = k; let e = with(x).err().expect("refused"); assert!(e.contains("a flag not 0 or 1"), "{e}"); }
    for (format, switches) in [(13, 3), (14, 4), (15, 6), (16, 7), (17, 8), (18, 9), (19, 10)] {
        let mut old = fv_mind_lab::long::ck::Cx::writer();
        old.v(format); old.v((now.len() - at - 10 + switches) as i64);
        old.buf.extend_from_slice(&now[at..at + 1 + switches]); old.buf.extend_from_slice(&now[at + 11..]);
        let (_, rb) = with(old.buf.clone()).expect("an older format opens");
        assert_eq!(rb.differs(), "A TRIAL, not the game's animals: harmwalk");
        assert_eq!(save::brain_bytes(&rb), now, "format {format} saved again, it is the same run in today's format");
        for cut in [2, 5, 8, old.buf.len() / 2, old.buf.len() - 1] { assert!(with(old.buf[..cut].to_vec()).is_err(), "format {format} cut at {cut}"); }
    }
}

/// A run saved in the breeding season goes on exactly too: a brood partly hatched, eggs still to come, chicks begging and a mother
/// feeding them. (The runs above are all of January.)
#[test]
fn a_run_saved_while_eggs_are_hatching_resumes_exactly() {
    let (mut s, mut b) = fv_wildlife::drivers::nesting(31);
    // (On until some brood is part hatched and a chick begs, not at the start of a day.)
    let part = |s: &Sim| s.animals.iter().any(|a| a.sp == TIT_I && a.preg_n > 0 && s.animals.iter().any(|c| c.mother == Some(a.id)));
    let begs = |s: &Sim| (0..s.animals.len()).any(|i| s.nest_of(i).is_some() && s.brood_need(i).is_some());
    let mid_day = |s: &Sim| (s.tick - fv_wildlife::sim::EPOCH) % DAY > DAY / 3;
    while !(part(&s) && begs(&s) && mid_day(&s)) { s.step(&mut b); assert!(s.day() < 160, "no brood hatched over days"); }
    let chicks = s.stats.births[TIT_I as usize];
    let x = save::save_run(&s, &b);
    let (mut r, mut rb) = save::load_run(&x).expect("loads");
    assert_eq!(save::save_run(&r, &rb), x, "save(load(x)) == x");
    for _ in 0..4 * DAY { s.step(&mut b); r.step(&mut rb); }
    assert!(s.stats.births[TIT_I as usize] > chicks, "chicks hatched after the save");
    assert_eq!(r.state_hash(), s.state_hash(), "resumed sim differs");
    assert_eq!(save::minds_hash(&rb), save::minds_hash(&b), "resumed minds differ");
    assert_eq!((r.mass_gap(), r.energy_gap()), (0, 0));
}
