//! **Distance walked** (a measure only; never saved, hashed or read by a mind or the world): per
//! person-day, the metres each living body walked on its own legs (`world::WalkTick`, the
//! sub-steps' sum the body's energy is billed for; a carried child walks nothing), and walks to
//! water. Held by the run outside the minds and `Sim::meas`, like the habit studies
//! (`Sim::study`); off with the mode part `nostudy`.
//!
//! A day here is a run day (`Sim::day`, from 6 in the morning), so a checkpoint, always between
//! run days, closes one. The counter is not in the saved state (`save::save` writes the same
//! bytes with it or without it, and it is never hashed): a run resumed from one starts it afresh
//! there, so a month counted from a month's checkpoint is whole; only a walk under way at the
//! checkpoint is cut in two (its part after is a walk of its own). The stand-stills under way are
//! the exception: the harness keeps them with the caller's numbers in its checkpoints
//! (`Walks::carry`, `Walks::resume`), so a stretch over a checkpoint is counted once, whole, as in
//! an unbroken run.
//!
//! **A walk** is a run of ticks in which the body moved, for one thing (the handle walked to or
//! used; a walk on a bearing; a flight): it ends at the first tick without moving, or when what
//! it moves for changes. **A walk to water** is one for a drink or to a water place (lake, stream,
//! spring, well, water store), or one that ends in drinking (a drink in its last moving tick or
//! the tick after).
//!
//! **Who walked** (the 20-year confirmation's follow-up): each closed person-day is also counted in
//! its group, adults (villagers of `ADULT_D` and over, the people the walking budget is for),
//! children (villagers under it) and wanderers, and a person-day of `LONG_M` or more is kept with
//! the walker's id, age, job and village (`LongDay`, `long-walks.csv`). Still a measure only.
//!
//! **Forage metres** (the walking fixes' measure): the metres walked in ticks whose act was the
//! forage layer's trip (`forage1`: the body walking to the place a trip under way is going to),
//! counted for adults (`WalkSum::adult_forage_km` against `adult_km`). And, when asked for
//! (`Walks::log_days`, `long_run --days-log`), every closed person-day as a row (`DayRow`,
//! `days.csv`): who, group, job, metres and forage metres.
//!
//! **Wanderers' legs and nights** (the day stages' measure, in every mode): legs of a wanderer's
//! round ended at their camp (`bridge::Villager::wl`), and at 2 in the morning each living
//! wanderer counted, and whether it is camped out (beyond `OUT_M` of every hut) and unsheltered
//! (beyond the hut's shelter, `world::SHELTER_M`).

use super::bridge::{JOB_CARRIER, JOB_CHILD, JOB_FIRE, JOB_HUNTER, JOB_NONE, JOB_WOOD};
use super::sense::Outcome;
use super::world::{WalkTick, World, DAY_S, START};

/// A person-day this long or longer (m) is kept whole (`LongDay`): the adult budget's ~30 km.
pub const LONG_M: u32 = 30_000;
/// A wanderer beyond this of every hut at night (m) is camped out (a village's range, `world::CHILD_RANGE`).
pub const OUT_M: i64 = super::world::CHILD_RANGE.get();

/// A job's name, as the files write it.
pub fn job_name(job: u8) -> &'static str {
    match job { JOB_NONE => "none", JOB_HUNTER => "hunter", JOB_WOOD => "wood", JOB_FIRE => "fire", JOB_CARRIER => "carrier", JOB_CHILD => "child", _ => "other" }
}

/// Whose person-day: an adult villager, a child villager, a wanderer (`WalkSum`'s groups).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group { Adult, Child, Wanderer }

/// One person-day of `LONG_M` or more: the run day, the person (`Ext3::uid`, and its slot), age
/// (days) and job at the day's end, home village (a wanderer's is where it was founded), metres.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LongDay { pub day: u32, pub uid: u32, pub slot: u32, pub age_d: i32, pub job: u8, pub village: u8, pub wanderer: bool, pub m: u32 }
impl LongDay {
    pub const CSV_HEAD: &'static str = "day,uid,slot,age_d,age_y,job,village,wanderer,m";
    pub fn csv(&self) -> String { format!("{},{},{},{},{},{},{},{},{}", self.day, self.uid, self.slot, self.age_d, self.age_d.div_euclid(365), job_name(self.job), self.village, self.wanderer as u8, self.m) }
}

/// One closed person-day (`Walks::log_days`): the run day, the person (`Ext3::uid`, and its slot),
/// its group (0 adult, 1 child, 2 wanderer), job, age (years) and village at the day's end, the
/// metres it walked and of them those on a forage trip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DayRow { pub day: u32, pub uid: u32, pub slot: u32, pub group: u8, pub job: u8, pub age_y: i32, pub village: u8, pub m: u32, pub forage_m: u32 }
impl DayRow {
    pub const CSV_HEAD: &'static str = "day,uid,slot,group,job,age_y,village,m,forage_m";
    pub fn csv(&self) -> String { format!("{},{},{},{},{},{},{},{},{}", self.day, self.uid, self.slot, self.group, job_name(self.job), self.age_y, self.village, self.m, self.forage_m) }
}

#[derive(Clone, Copy, Debug, Default)]
struct Seg { m: i64, key: u64, water: bool, drank: bool }

/// The counter: today's metres per slot, the walks under way, and since the last `take`, every
/// closed person-day's metres and the walks.
#[derive(Clone, Debug)]
pub struct Walks {
    /// The run day being counted (`u32::MAX`: not started).
    day: u32,
    today: Vec<i64>,
    seg: Vec<Seg>,
    days: Vec<u32>,
    /// The same person-days by group (`Group`: adults, children, wanderers).
    by: [Vec<u32>; 3],
    long: Vec<LongDay>,
    walks: u64, walks_m: i64, water: u64, water_m: i64,
    /// Stand-stills past the cap (`Still`): each slot's stretch under way (ticks, of them awake),
    /// and since the last `take` the person-ticks past the cap, of them still, and the stretches
    /// that reached `STILL_LONG_S` (all, and by their awake ticks alone).
    still: Vec<(u32, u32)>, harm_ticks: u64, still_ticks: u64, still_long: u64, still_long_awake: u64,
    /// ... and the same for thirst alone past the cap.
    still_w: Vec<(u32, u32)>, still_long_w: u64, still_long_w_awake: u64,
    /// `harm2`'s counts since the last `take` (`bridge::Villager::pm`: searches begun, thinks given
    /// a search walk, of them held against a moving act (`harm3`), a drink or meal in reach let go first).
    pulls: [u64; 4],
    /// Today's forage metres per slot; since the last `take`, adults' metres and of them forage
    /// metres; and, when `log_days`, each closed person-day.
    forage_today: Vec<i64>, adult_m: i64, adult_forage_m: i64,
    pub log_days: bool, rows: Vec<DayRow>,
    /// Since the last `take`: wanderers' legs ended at their camp; wanderer-nights, of them camped
    /// out, and unsheltered.
    legs: u64, nights: [u64; 3],
}
impl Default for Walks { fn default() -> Walks { Walks { day: u32::MAX, today: vec![], seg: vec![], days: vec![], by: [vec![], vec![], vec![]], long: vec![], walks: 0, walks_m: 0, water: 0, water_m: 0, still: vec![], harm_ticks: 0, still_ticks: 0, still_long: 0, still_long_awake: 0, still_w: vec![], still_long_w: 0, still_long_w_awake: 0, pulls: [0; 4], forage_today: vec![], adult_m: 0, adult_forage_m: 0, log_days: false, rows: vec![], legs: 0, nights: [0; 3] } } }

/// **Standing still past the cap** (the pull past the cap's measure, for any arm): a body with a
/// need past the old cap (`World::harm_felt`, by the body alone: a lethal limit within the
/// horizon at rest, whether or not the arm feels it) that neither moved nor ate nor drank this
/// tick stands still; a stretch of such ticks ends at a tick that isn't one. A carried child, and a
/// body `DOWN`, can't move and aren't counted. A stretch is counted once, when it reaches this
/// long (all its ticks; and, apart, when its awake ticks alone do); and the same for thirst alone
/// past the cap.
pub const STILL_LONG_S: u64 = 12 * 3600;
/// `Walks::carry`'s first number, so a checkpoint's caller's numbers are known to hold it.
pub const CARRY_TAG: i64 = 0x5717_1c0d;

/// A group's person-days and their metres (mean, and nearest-rank median, 90th and 99th
/// percentiles, the most).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spread { pub person_days: u64, pub mean: f64, pub p50: u32, pub p90: u32, pub p99: u32, pub max: u32 }
impl Spread {
    fn of(days: &[u32]) -> Spread {
        let mut v = days.to_vec();
        v.sort_unstable();
        let n = v.len();
        let rank = |p: u64| if n == 0 { 0 } else { v[((p as usize * n).div_ceil(100)).clamp(1, n) - 1] };
        Spread { person_days: n as u64, mean: if n == 0 { 0.0 } else { v.iter().map(|&x| x as f64).sum::<f64>() / n as f64 }, p50: rank(50), p90: rank(90), p99: rank(99), max: v.last().copied().unwrap_or(0) }
    }
}

/// A stretch's summary (`Walks::summary`): person-days and their metres (mean, and nearest-rank
/// median, 90th and 99th percentiles), walks, and walks to water (how many, metres); then the
/// person-days of adults, children and wanderers apart (`Spread`), and how many were `LONG_M` or more.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WalkSum { pub person_days: u64, pub mean: f64, pub p50: u32, pub p90: u32, pub p99: u32, pub max: u32, pub walks: u64, pub walks_m: i64, pub water: u64, pub water_m: i64,
    pub adult: Spread, pub child: Spread, pub wanderer: Spread, pub long_days: u64,
    /// Standing still past the cap: person-hours past the cap, of them still, and the stretches
    /// that reached `STILL_LONG_S` (all, and by their awake ticks alone).
    pub harm_h: f64, pub harm_still_h: f64, pub still_long: u64, pub still_long_awake: u64,
    /// ... and the stretches of thirst alone past the cap.
    pub still_long_w: u64, pub still_long_w_awake: u64,
    /// `harm2`'s searches (`bridge::Villager::pm`): begun, thinks given a search walk, of them held
    /// against a moving act (`harm3`), and drinks or meals in reach let go first.
    pub search_starts: u64, pub search_thinks: u64, pub search_held: u64, pub search_ate: u64,
    /// Adults' metres in all (km), and of them on a forage trip.
    pub adult_km: f64, pub adult_forage_km: f64,
    /// Wanderers' legs ended at their camp; wanderer-nights, of them camped out (beyond `OUT_M` of
    /// every hut) and unsheltered (beyond `world::SHELTER_M`).
    pub wander_legs: u64, pub wander_nights: u64, pub wander_nights_out: u64, pub wander_nights_open: u64 }
impl WalkSum {
    /// The columns, the first ten as the counter first wrote them (later ones only added after).
    pub const CSV_HEAD: &'static str = "person_days,mean_m,median_m,p90_m,p99_m,max_m,walks,walks_km,water_walks,water_km,adult_person_days,adult_mean_m,adult_median_m,adult_p90_m,adult_p99_m,adult_max_m,child_person_days,child_median_m,child_p90_m,child_p99_m,wanderer_person_days,wanderer_median_m,wanderer_p90_m,wanderer_p99_m,long_days,harm_h,harm_still_h,still12,still12_awake,still12_thirst,still12_thirst_awake,search_starts,search_thinks,search_held,search_ate,adult_km,adult_forage_km,wander_legs,wander_nights,wander_nights_out,wander_nights_open";
    pub fn csv(&self) -> String {
        let (a, c, w) = (&self.adult, &self.child, &self.wanderer);
        format!("{},{:.0},{},{},{},{},{},{:.1},{},{:.1},{},{:.0},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.1},{:.1},{},{},{},{},{},{},{},{},{:.1},{:.1},{},{},{},{}", self.person_days, self.mean, self.p50, self.p90, self.p99, self.max, self.walks, self.walks_m as f64 / 1e3, self.water, self.water_m as f64 / 1e3,
            a.person_days, a.mean, a.p50, a.p90, a.p99, a.max, c.person_days, c.p50, c.p90, c.p99, w.person_days, w.p50, w.p90, w.p99, self.long_days, self.harm_h, self.harm_still_h, self.still_long, self.still_long_awake, self.still_long_w, self.still_long_w_awake, self.search_starts, self.search_thinks, self.search_held, self.search_ate, self.adult_km, self.adult_forage_km, self.wander_legs, self.wander_nights, self.wander_nights_out, self.wander_nights_open)
    }
    pub fn line(&self) -> String {
        format!("person-days {} walked m a person-day: mean {:.0} median {} p90 {} p99 {} max {}; walks {} ({:.1} km); to water {} ({:.1} km, mean {:.0} m); adults {} median {} p90 {} p99 {}; {} days of {} km or more", self.person_days, self.mean, self.p50, self.p90, self.p99, self.max,
            self.walks, self.walks_m as f64 / 1e3, self.water, self.water_m as f64 / 1e3, if self.water > 0 { self.water_m as f64 / self.water as f64 } else { 0.0 },
            self.adult.person_days, self.adult.p50, self.adult.p90, self.adult.p99, self.long_days, LONG_M / 1000)
    }
    pub fn json(&self) -> String {
        format!("{{\"person_days\": {}, \"mean_m\": {:.0}, \"median_m\": {}, \"p90_m\": {}, \"p99_m\": {}, \"walks_to_water\": {}, \"water_km\": {:.1}, \"adult_person_days\": {}, \"adult_median_m\": {}, \"adult_p90_m\": {}, \"adult_p99_m\": {}, \"long_days\": {}}}",
            self.person_days, self.mean, self.p50, self.p90, self.p99, self.water, self.water_m as f64 / 1e3, self.adult.person_days, self.adult.p50, self.adult.p90, self.adult.p99, self.long_days)
    }
}

impl Walks {
    fn close(&mut self, i: usize) {
        let s = std::mem::take(&mut self.seg[i]);
        if s.m <= 0 { return; }
        self.walks += 1; self.walks_m += s.m;
        if s.water || s.drank { self.water += 1; self.water_m += s.m; }
    }
    /// After a world tick: its walking (`World::walk_log`) into the counts, and a run day that
    /// has ended closed for every living body (`who`: a slot's job, read when a day closes, and
    /// whether its act this tick is a forage trip's).
    pub fn tick(&mut self, w: &World, who: impl Fn(usize) -> (u8, bool)) {
        let Some(log) = w.walk_log.as_ref() else { return };
        let n = w.bodies.len();
        if self.today.len() < n { self.today.resize(n, 0); self.seg.resize(n, Seg::default()); self.still.resize(n, (0, 0)); self.still_w.resize(n, (0, 0)); }
        if self.forage_today.len() < n { self.forage_today.resize(n, 0); }
        // (The tick began at `t - TICK`, in the day being counted.)
        let day = |t: u64| (t.saturating_sub(START) / DAY_S) as u32;
        if self.day == u32::MAX { self.day = day(w.t - super::world::TICK); }
        let long_ticks = (STILL_LONG_S / super::world::TICK) as u32;
        for (i, b) in w.bodies.iter().enumerate() {
            if !b.alive { self.today[i] = 0; self.forage_today[i] = 0; self.seg[i] = Seg::default(); self.still[i] = (0, 0); self.still_w[i] = (0, 0); continue; }
            let x: WalkTick = log.get(i).copied().unwrap_or_default();
            let drank = b.outcomes.iter().any(|o| matches!(o, Outcome::Drank { .. }));
            // (Standing still past the cap.)
            let h = if !w.carried(i) && !b.down() { w.harm_felt(i) } else { [0; 3] };
            let still = x.m == 0 && !b.outcomes.iter().any(|o| matches!(o, Outcome::Drank { .. } | Outcome::Ate { .. }));
            if h.iter().any(|&h| h > 1000) {
                self.harm_ticks += 1;
                if still {
                    self.still_ticks += 1;
                    let st = &mut self.still[i];
                    st.0 += 1; if !b.asleep { st.1 += 1; }
                    if st.0 == long_ticks { self.still_long += 1; }
                    if !b.asleep && st.1 == long_ticks { self.still_long_awake += 1; }
                } else { self.still[i] = (0, 0); }
            } else { self.still[i] = (0, 0); }
            if h[0] > 1000 && still {
                let st = &mut self.still_w[i];
                st.0 += 1; if !b.asleep { st.1 += 1; }
                if st.0 == long_ticks { self.still_long_w += 1; }
                if !b.asleep && st.1 == long_ticks { self.still_long_w_awake += 1; }
            } else { self.still_w[i] = (0, 0); }
            if x.m > 0 {
                if self.seg[i].m > 0 && self.seg[i].key != x.key { self.close(i); }
                let s = &mut self.seg[i];
                s.m += x.m; s.key = x.key; s.water = x.water; s.drank |= drank;
                self.today[i] += x.m;
                if who(i).1 { self.forage_today[i] += x.m; }
            } else if self.seg[i].m > 0 {
                self.seg[i].drank |= drank;
                self.close(i);
            }
        }
        // (Wanderers at 2 in the morning.)
        if (w.t.saturating_sub(START) % DAY_S) == 20 * 3600 {
            for b in w.bodies.iter().filter(|b| b.alive && b.wanderer) {
                let d = w.huts.iter().map(|&(h, _)| { let q = &w.places[h]; super::fixed::dist((q.x - b.x) as i64, (q.y - b.y) as i64) }).min().unwrap_or(i64::MAX);
                self.nights[0] += 1;
                if d > OUT_M { self.nights[1] += 1; }
                if d > super::world::SHELTER_M.get() { self.nights[2] += 1; }
            }
        }
        let now = day(w.t);
        if now != self.day {
            for (i, b) in w.bodies.iter().enumerate() {
                if b.alive {
                    let m = self.today[i].clamp(0, u32::MAX as i64) as u32;
                    let fm = self.forage_today[i].clamp(0, u32::MAX as i64) as u32;
                    self.days.push(m);
                    let g = if b.wanderer { Group::Wanderer } else if w.adult(i) { Group::Adult } else { Group::Child };
                    self.by[g as usize].push(m);
                    if g == Group::Adult { self.adult_m += m as i64; self.adult_forage_m += fm as i64; }
                    let uid = w.ext3.uid.get(i).copied().unwrap_or(i as u32);
                    if m >= LONG_M || self.log_days {
                        let job = who(i).0;
                        if m >= LONG_M { self.long.push(LongDay { day: self.day, uid, slot: i as u32, age_d: w.age(i), job, village: b.village, wanderer: b.wanderer, m }); }
                        if self.log_days { self.rows.push(DayRow { day: self.day, uid, slot: i as u32, group: g as u8, job, age_y: w.age(i).div_euclid(365), village: b.village, m, forage_m: fm }); }
                    }
                }
                self.today[i] = 0; self.forage_today[i] = 0;
            }
            self.day = now;
        }
    }
    /// The person-days and walks since the last `take` (or the start).
    pub fn summary(&self) -> WalkSum {
        let all = Spread::of(&self.days);
        WalkSum { person_days: all.person_days, mean: all.mean, p50: all.p50, p90: all.p90, p99: all.p99, max: all.max,
            walks: self.walks, walks_m: self.walks_m, water: self.water, water_m: self.water_m,
            adult: Spread::of(&self.by[Group::Adult as usize]), child: Spread::of(&self.by[Group::Child as usize]), wanderer: Spread::of(&self.by[Group::Wanderer as usize]), long_days: self.long.len() as u64,
            harm_h: self.harm_ticks as f64 * super::world::TICK as f64 / 3600.0, harm_still_h: self.still_ticks as f64 * super::world::TICK as f64 / 3600.0, still_long: self.still_long, still_long_awake: self.still_long_awake, still_long_w: self.still_long_w, still_long_w_awake: self.still_long_w_awake,
            search_starts: self.pulls[0], search_thinks: self.pulls[1], search_held: self.pulls[2], search_ate: self.pulls[3],
            adult_km: self.adult_m as f64 / 1e3, adult_forage_km: self.adult_forage_m as f64 / 1e3,
            wander_legs: self.legs, wander_nights: self.nights[0], wander_nights_out: self.nights[1], wander_nights_open: self.nights[2] }
    }
    /// The stand-stills under way (`Still`), for a checkpoint's caller's numbers, so a stretch over
    /// the checkpoint goes on when the run is resumed from it (`resume`): `CARRY_TAG`, then for
    /// each slot with one under way, the slot and its two stretches (all needs, thirst alone), each
    /// as its ticks and awake ticks packed in one number.
    pub fn carry(&self) -> Vec<i64> {
        let pack = |(a, b): (u32, u32)| ((a as i64) << 32) | b as i64;
        let mut v = vec![CARRY_TAG];
        for i in 0..self.still.len().max(self.still_w.len()) {
            let (a, w) = (self.still.get(i).copied().unwrap_or((0, 0)), self.still_w.get(i).copied().unwrap_or((0, 0)));
            if a != (0, 0) || w != (0, 0) { v.extend([i as i64, pack(a), pack(w)]); }
        }
        v
    }
    /// Take up the stand-stills under way that `carry` kept (anything else, as from a checkpoint
    /// written before it, is left: the stretches start afresh).
    pub fn resume(&mut self, v: &[i64]) {
        if v.first() != Some(&CARRY_TAG) || (v.len() - 1) % 3 != 0 { return; }
        let unpack = |x: i64| ((x >> 32) as u32, x as u32);
        for r in v[1..].chunks_exact(3) {
            let i = r[0] as usize;
            if self.still.len() <= i { self.still.resize(i + 1, (0, 0)); self.still_w.resize(i + 1, (0, 0)); }
            self.still[i] = unpack(r[1]); self.still_w[i] = unpack(r[2]);
        }
    }
    /// Add one villager's `harm2` counts (`bridge::Villager::pm`, taken from it).
    pub fn pulls(&mut self, c: [u32; 4]) { for k in 0..4 { self.pulls[k] += c[k] as u64; } }
    /// Add one villager's legs ended at their camp (`bridge::Villager::wl`, taken from it).
    pub fn legs(&mut self, n: u32) { self.legs += n as u64; }
    /// The person-days of `LONG_M` or more since the last `take`.
    pub fn long_days(&self) -> &[LongDay] { &self.long }
    /// The person-days closed since the last `take`, when `log_days`.
    pub fn day_rows(&self) -> &[DayRow] { &self.rows }
    /// `summary`, then start a new stretch (walks under way and today's metres carry on).
    pub fn take(&mut self) -> WalkSum {
        let s = self.summary();
        self.days.clear(); for v in &mut self.by { v.clear(); } self.long.clear(); self.walks = 0; self.walks_m = 0; self.water = 0; self.water_m = 0;
        self.harm_ticks = 0; self.still_ticks = 0; self.still_long = 0; self.still_long_awake = 0; self.still_long_w = 0; self.still_long_w_awake = 0; self.pulls = [0; 4];
        self.adult_m = 0; self.adult_forage_m = 0; self.rows.clear(); self.legs = 0; self.nights = [0; 3];
        s
    }
}
