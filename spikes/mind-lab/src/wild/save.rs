//! Checkpoints of a stand-in run (`wild::sim::Sim`): the world's changing state, every mind (the
//! people layer, as `long::ck` saves it), each mind's scene and the bookkeeping of its senses, and
//! the measures, as integers. A run saved and resumed in a fresh process ends exactly where an
//! unbroken one does; a damaged file is refused.
//!
//! **The file** (fixed-width numbers little-endian), as `long::checkpoint`'s with its own magic:
//!
//! | bytes | what |
//! |---|---|
//! | 8 | `FVWILDCK` |
//! | 4 | format version (`VERSION`) |
//! | 8 | body length |
//! | body | varints: the spec (mode, seed, days), the world time, the state, the caller's numbers |
//! | 8 | the run's state hash (`Sim::state_hash`) at the save |
//! | 8 | a check over everything before it |
//!
//! **Loading** rebuilds the world and its people from the spec (the terrain, features and founding
//! are fixed by the seed), reads every changing field into place, and refuses the file unless the
//! rebuilt run gives the stored hash.

use super::bridge::{Known, MStats, Mental, MentalExt, MentalExt2, MentalExt3, MentalExt4, MentalExt5, MentalExt6, MentalExt7, MentalExt8, MentalExt9, MentalExt10, MentalExt11, MentalExt12, MentalExt13, MentalExt14, MentalExt15, MentalExt16, MentalExt17, MentalExt18, MentalExt19, MentalExt20, MentalExt21, MentalExt22, MentalExt23, MentalExt24, MentalExt25, MentalExt26, MentalExt27, HarmSearch, NutNews, Patch, Round, Villager};
use super::sense::{Act, Danger, Felt, Handle, Look, Outcome, Posture, Stuff};
use super::sim::{Ext8, ExtF, Measures, Sim, Spec};
use super::vital::{Accid, ExtD24, Ill, LeftRec};
use super::world::{DeathAt, Ext4, Follow, BirthRec, Body, Burn, Cause, DeathRec, Ext, Ext2, Ext3, Ext9, Ext11, Ext12, Ext13, Herd, Pack, Place, Sound, Weather, What, World, WorldStats};
use crate::long::ck::{fresh, inplace, units, Ck, Cx};
use crate::rng::mix;

pub const MAGIC: &[u8; 8] = b"FVWILDCK";
/// 1: the first format (6 Dec). 2: the world's and minds' added state for long-sims note 03
/// (`world::Ext`, `bridge::MentalExt`). Note 04's added state (`world::Ext2`, each villager's
/// `bridge::MentalExt2` and its mind's `found_empty`) follows the measures, only for a mode that
/// uses it (`Setup::uses4`, known from the spec before the state is read), so version 2 files of
/// every earlier mode are unchanged. 3 (24 Dec): the body in `long::ck::FORM`: expectation rows
/// sparse (only their non-zero cells), and the habit studies' counters only for a run that
/// records them (`Sim::record_studies`), after each mind's chains. Version 2 files still load
/// (read in `long::ck::FORM_DENSE`; their counters are dropped unless the loader asks for them).
/// 4 (27 Dec, bug 84): each mind's `fade_now` with `emptyfade`. A version 3 or older file
/// loads with it set to the mind's last think (`Mind::last_think`), the tick it was last set at
/// (0 without `empty`, where it is never set). 5 (28 Dec, uax2): the body is version 4's, byte
/// for byte; the stored hash now covers each mind's last think's report and `fade_now`
/// (`Mind::hash`). A version 4 or older file is checked against the hash those builds made
/// (`mind::hashed_as_before_report`), and is written with it. 6 (28 Dec, lead note 85v4): the body
/// is version 5's, byte for byte; runs now have `herewalk` (`BridgeCfg::here_walk`) on unless the
/// mode says `noherewalk`, and it is in the hash (`0x014e`). A version 5 or older file was made
/// by a build without it, so it loads with it off and goes on as it was saved; this build writes
/// an older version only for a run with it off. 7 (31 Dec, lead note uxhv): the body is version
/// 6's, byte for byte; runs now have `plants4` (`Switches::plants4`) on unless the mode says
/// `noplants4`, and it is in the hash (`0x0173`). A version 6 or older file loads with it off: its
/// places keep the stock they were saved with and grow as they did. 8 (1 Jan 2027): the body is
/// version 7's, byte for byte, but for a run with `resthere` or `nightmind`, which also holds each
/// mind's rest where I stand (`mind::Config::rest_here`) and at a known place
/// (`rest_at_place`): a newborn in a wanderer's old slot has them where the slot's founder hadn't.
/// A version 7 file of such a run loads as before (refused if it holds such a birth).
pub const VERSION: u32 = 8;
/// The oldest version this build reads.
pub const VERSION_OLDEST: u32 = 2;
/// The body form of a file version.
fn form_of(ver: u32) -> u32 { if ver >= 3 { crate::long::ck::FORM } else { crate::long::ck::FORM_DENSE } }
/// The layout of WO23's contest state (`aggr`), written at its head. Before it (ef8d32d–c188ffd)
/// there was none; 0xa66e_0002 adds graded wounds (`fv-wounds`, held as its own versioned bytes),
/// `downed` and `held`; 0xa66e_0003 adds the wound tally (`World::x_tally`). 0002 still reads,
/// with an empty tally.
pub const AGGR_LAYOUT: u64 = 0xa66e_0003;

impl Ck for Handle {
    fn ck(&mut self, c: &mut Cx) { self.0.ck(c); }
    fn blank() -> Option<Self> { Some(Handle(0)) }
}
fresh!(Felt { secs, bearing });
units!(Stuff [Earth, Water, Stone, Wood, Leaf, Ash, Fur, Skin, Flame, Built, Meat]);
units!(Posture [Still, Walking, Running, Lying, Display, Threat, Striking]);
fresh!(Look { stuff, size, posture, face, legs, fangs, fruit, water, cracked, glow, smoke, carrying, odour, roof });
fresh!(Danger { heat, heat_ahead, smoke, from, growing, chill });
units!(Cause [Cold, Hunger, Thirst, Fire, Predator, Old, Birth, Newborn, IllWater, IllFood, IllWound, IllContact, IllOther, Accident, Violence]);

/// An enum with a tag and up to two numbers (or a handle) per variant.
impl Ck for Act {
    fn ck(&mut self, c: &mut Cx) {
        let (tag, mut h, mut a, mut b): (i64, u64, i64, i64) = match *self {
            Act::Stay => (0, 0, 0, 0), Act::Walk { bearing, secs } => (1, 0, bearing as i64, secs as i64), Act::WalkTo(h) => (2, h.0, 0, 0), Act::Flee { from, run } => (3, 0, from as i64, run as i64),
            Act::Eat(h) => (4, h.0, 0, 0), Act::Drink(h) => (5, h.0, 0, 0), Act::Wash(h) => (6, h.0, 0, 0), Act::PickUp(h) => (7, h.0, 0, 0), Act::PutDown => (8, 0, 0, 0),
            Act::LightFire(h) => (9, h.0, 0, 0), Act::Tend(h) => (10, h.0, 0, 0), Act::Strike(h) => (11, h.0, 0, 0), Act::Sleep => (12, 0, 0, 0), Act::Brace => (13, 0, 0, 0),
            Act::Display(h) => (14, h.0, 0, 0), Act::Threaten(h) => (15, h.0, 0, 0), Act::Shove(h) => (16, h.0, 0, 0), Act::Attack(h) => (17, h.0, 0, 0), Act::GetUp => (18, 0, 0, 0),
        };
        let tag = c.v(tag); h.ck(c); a.ck(c); b.ck(c);
        if !c.reading || c.bad() { return; }
        let hh = Handle(h);
        let (a16, b32) = (u16::try_from(a).unwrap_or(0), u32::try_from(b).unwrap_or(0));
        *self = match tag {
            0 => Act::Stay, 1 => Act::Walk { bearing: a16, secs: b32 }, 2 => Act::WalkTo(hh), 3 => Act::Flee { from: a16, run: b != 0 }, 4 => Act::Eat(hh), 5 => Act::Drink(hh), 6 => Act::Wash(hh), 7 => Act::PickUp(hh),
            8 => Act::PutDown, 9 => Act::LightFire(hh), 10 => Act::Tend(hh), 11 => Act::Strike(hh), 12 => Act::Sleep, 13 => Act::Brace, 14 => Act::Display(hh), 15 => Act::Threaten(hh), 16 => Act::Shove(hh), 17 => Act::Attack(hh), 18 => Act::GetUp, _ => { c.fail("an unknown act"); Act::Stay }
        };
    }
    fn blank() -> Option<Self> { Some(Act::Stay) }
}
impl Ck for Outcome {
    fn ck(&mut self, c: &mut Cx) {
        let (tag, mut h, mut a): (i64, u64, i64) = match *self {
            Outcome::Arrived(h) => (0, h.0, 0), Outcome::Ate { h, kj } => (1, h.0, kj as i64), Outcome::Drank { h, ml } => (2, h.0, ml as i64), Outcome::Washed(h) => (3, h.0, 0),
            Outcome::Got { h, g } => (4, h.0, g as i64), Outcome::Fed { h, g } => (5, h.0, g as i64), Outcome::Lit { h, caught } => (6, h.0, caught as i64), Outcome::Struck { h, hit } => (7, h.0, hit as i64), Outcome::Failed(h) => (8, h.0, 0), Outcome::Refused(h) => (9, h.0, 0), Outcome::Hit { by, blow } => (10, by.0, blow as i64),
        };
        let tag = c.v(tag); h.ck(c); a.ck(c);
        if !c.reading || c.bad() { return; }
        let (h, a32) = (Handle(h), i32::try_from(a).unwrap_or(0));
        *self = match tag {
            0 => Outcome::Arrived(h), 1 => Outcome::Ate { h, kj: a32 }, 2 => Outcome::Drank { h, ml: a32 }, 3 => Outcome::Washed(h), 4 => Outcome::Got { h, g: a32 }, 5 => Outcome::Fed { h, g: a32 },
            6 => Outcome::Lit { h, caught: a != 0 }, 7 => Outcome::Struck { h, hit: a != 0 }, 8 => Outcome::Failed(h), 9 => Outcome::Refused(h), 10 => Outcome::Hit { by: h, blow: a != 0 }, _ => { c.fail("an unknown outcome"); Outcome::Failed(h) }
        };
    }
    fn blank() -> Option<Self> { Some(Outcome::Failed(Handle(0))) }
}
impl Ck for What {
    fn ck(&mut self, c: &mut Cx) {
        let (tag, mut a): (i64, i64) = match *self {
            What::Lake(s) => (0, s as i64), What::Reach(f) => (1, f as i64), What::Spring => (2, 0), What::Rock => (3, 0), What::Tree => (4, 0), What::Plant(s) => (5, s as i64), What::Wood => (6, 0),
            What::Hut(k) => (7, k as i64), What::Hearth(k) => (8, k as i64), What::Carcass => (9, 0), What::Well(k) => (10, k as i64), What::Store(k) => (11, k as i64), What::Larder(k) => (12, k as i64),
        };
        let tag = c.v(tag); a.ck(c);
        if !c.reading || c.bad() { return; }
        *self = match tag {
            0 => What::Lake(a as u16), 1 => What::Reach(a as u32), 2 => What::Spring, 3 => What::Rock, 4 => What::Tree, 5 => What::Plant(a as u8), 6 => What::Wood, 7 => What::Hut(a as u8), 8 => What::Hearth(a as u8), 9 => What::Carcass, 10 => What::Well(a as u8), 11 => What::Store(a as u8), 12 => What::Larder(a as u8),
            _ => { c.fail("an unknown place"); What::Rock }
        };
    }
    fn blank() -> Option<Self> { Some(What::Rock) }
}
fresh!(Place { key, what, x, y, patch, amount, cap, on, lit, out_at, since, thr, burnt });
fresh!(Body { x, y, alive, died, pace, village, face, wanderer, fed, fat, dry, core, wet, dirt, pain, wounds, burn, asleep, slept_at, carry, act, moved, posture, skin_w, danger, peak, outcomes, seen, smelt, fed_at,
    eaten, burnt_j, drunk, lost, got_g, fed_g, e0, w0 });
fresh!(Herd { x, y, n, winter, summer, face, ran });
fresh!(Pack { x, y, den, hunger, face, calm_until, attacks });
fresh!(Burn { patch, heat, left });
fresh!(Weather { block, wet, rain, wind_from, wind, cloud, snap, dry, ground });
fresh!(Sound { x, y, db10, voice, words, to, by });
fresh!(WorldStats { fires_started, lightning, escaped_hearths, spotting, patches_burnt, attacks, kills_game, hunts_hit, lit_ok, lit_failed, snaps, wood_burnt_g, heat_kj });
fresh!(Ext { detour, front, skin, water, filled, poured, spilt, store_drunk, larder0, larder_eaten });
inplace!(World { t, places, bodies, herds, packs, fuel, burning, weather, smell, sounds, heard_now, stats, ext } skip { seed, sw, terrain, made0, buckets, bw, huts, index, ext2, ext3, ext4, d24, found_age, land, lakes_lab, hut_water, x9, refused_now, pace_cap, x11, x12, g22, x_aggr, x_tally, x_stand, x_wet, fetched_now, at_shore, stall, stalls, stall_w, walk_want, walk_left, walk_sum, walk_log, spent_now, held_w });
fresh!(BirthRec { day, uid, slot, mother, mother_slot, village, gap_links, gap_places });
fresh!(DeathRec { day, uid, slot, cause, age, village });
/// `birth24`'s part of decision 24's state (`ill24`'s is `Ill`, saved apart).
impl Ck for ExtD24 {
    fn ck(&mut self, c: &mut Cx) { self.doom_day.ck(c); self.doom_cause.ck(c); self.mothers_doomed.ck(c); self.newborns_doomed.ck(c); self.unmilked.ck(c); self.gaps_cut.ck(c); self.prev_birth.ck(c); }
    fn blank() -> Option<Self> { Some(ExtD24::default()) }
}
fresh!(Accid { risk_ppb, ticks, infant_deaths, other_deaths, infant_r_sum, infant_days });
fresh!(LeftRec { day, uid, slot, age, village });
fresh!(Ill { sick, until, since, immune, noticed, foul, last_water, drinks_now, drinks_last, exposures, cases, wound_src, wound_cases, wound_deaths, expect_ppm });
fresh!(Ext3 { uid, female, born, life, last_birth, carer, mother, logged, next_uid, day_done, births, deaths, blocked, given_j, given_ml, got_j, got_ml, nuts, nuts_taken, nuts_put, nuts_dropped, dried, dried_spoilt });
fresh!(super::sim::Gen { retired });
fresh!(DeathAt { dist_m, wet, asleep, fat_mj });
fresh!(Follow { path, key, gx, gy, subs });
inplace!(Ext4 { wind_hist, hut_wind, hut_temp, hut_n, rain_h, snow_h, gale_h, frost_h, lit_h, died_at } skip { walk });
fresh!(MentalExt3 { nuts_seen, stack, bare });
fresh!(Ext2 { herd_tired, larder_spoilt, meat, meat_taken, meat_put, meat_dropped });
fresh!(MentalExt2 { rule_act, wind_from, wind, grounds, ground });
fresh!(Known { h, id, dry_id, ti, tj, bi, x, y, kind, fixed, view, look, secs, slot });
fresh!(Round { camps, next, leave_day, going });
fresh!(MStats { thinks, skipped, reflexes, nights, chores, woken_by });
fresh!(MentalExt { job, trips, by_sit, time_sit, last_act });
fresh!(Mental { me, known, next_id, faces, deer_slots, boar_slots, clock, last_think, needs, tod, asleep_since, cold, lonely, wake, round, stats, dead, dark_since, ext });
inplace!(Villager { p, scene, mental } skip { ext2, ext3, ext4, ext5, ext6, ext7, ext8, ext9, ext10, ext11, ext12, ext13, ext14, ext15, ext16, ext17, ext18, ext19, ext20, ext21, ext22, ext23, ext24, ext25, ext26, ext27, wl, pm, ext_aggr });
fresh!(MentalExt5 { refused, going, mind_going, held });
fresh!(Ext11 { turned, brought, shore, shore_failed, floor, older });
fresh!(Ext12 { larder, plant, none, opened });
fresh!(Ext13 { hungry });
fresh!(MentalExt6 { tried, going, fired });
fresh!(MentalExt7 { harms, credited, formed, cues, flights, recent });
fresh!(super::sim::Ext16 { eve });
fresh!(MentalExt8 { weighed, refused, outweighed, desperate, ate });
fresh!(super::sim::Ext17 { ate });
fresh!(MentalExt9 { time, held, fasting, harmed, used, relief, seen, n_relief, n_seen, n_guilt, tact, tn, ton });
fresh!(Patch { h, x, y, tol, own, own_n, soc, soc_n, soc_src, soc_by, fruit, fruit_day, skip_day, soc_day, stored });
fresh!(MentalExt10 { lit, set_at, lens, band, patches, going, route, visit, asked, asks, bite, ev });
fresh!(NutNews { h, nuts, day, x, y, src });
fresh!(MentalExt11 { nuts, given, nut_day, gsrc, gnext, asked, asks, kids, taught, told_at, ev });
fresh!(super::sim::ExtT { n });
fresh!(MentalExt12 { shown, learned, ev });
fresh!(super::sim::ExtW { n });
fresh!(MentalExt13 { view, tally, ev });
fresh!(super::sim::ExtW3 { n });
fresh!(MentalExt14 { ticks, ev });
fresh!(super::sim::ExtS7 { n });
fresh!(MentalExt15 { stores, ticks, ev });
fresh!(super::sim::ExtM1 { n });
fresh!(MentalExt16 { search, going, tried });
fresh!(MentalExt17 { seen, own_g, brought, ev });
fresh!(super::sim::ExtWd3 { n });
fresh!(super::conflict::Contest { j, h, kind, stake, mine, theirs, rounds, all, top, gone, since, down, armed_out });
fresh!(super::conflict::Seen { j, tick, down, top, ran, struck });
fresh!(super::conflict::MentalExtAggr { conf, day, c, on, record, away, away_from, pain0, seen, ev });
fresh!(super::sim::ExtA { n });
fresh!(super::world::ExtAggr { blows, wounds, kills, shoves, armed, log, wd, downed, held, last_wound });
// (`fv-wounds` keeps its own versioned layout; a checkpoint holds it as bytes.)
impl Ck for fv_wounds::Wounds {
    fn ck(&mut self, c: &mut Cx) {
        let mut b = if c.reading { Vec::new() } else { self.to_bytes() };
        b.ck(c);
        if c.reading { *self = fv_wounds::Wounds::from_bytes(&b).unwrap_or_else(|| { c.fail("wounds that don't read"); Default::default() }); }
    }
    fn blank() -> Option<Self> { Some(Default::default()) }
}
fresh!(MentalExt18 { fed_day, l8, walked, stopped, s2 });
fresh!(MentalExt19 { me, lm });
fresh!(MentalExt20 { s, forced, n });
fresh!(MentalExt21 { at, came, got, there, last, up, down });
fresh!(MentalExt22 { exp, at, slept, c0, l0, mc, ml, learnt, cued });
fresh!(MentalExt23 { founder, lit, founded, known });
fresh!(MentalExt24 { seen });
fresh!(MentalExt25 { exp, most });
fresh!(MentalExt27 { dusk, dark });
fresh!(MentalExt26 { unknown, margin, first, span, lit, then, then_at, caught, easy, hold, held });
fresh!(super::sim::ExtL8 { n });
fresh!(super::sim::ExtS2 { n });
fresh!(HarmSearch { need, x, y, since, n, wp });
fresh!(ExtF { n });
fresh!(super::world::Lie { down, since, weak_until, ups, refused });
fresh!(super::world::ExtWet { place, tinder, carry, skin });
fresh!(crate::people::world::Stand { people, deer, auto, ups, refused });
fresh!(crate::people::world::Lying { down, since, weak_until });
fresh!(Ext9 { shore, refused, held, run, run_max, back, back_ticks, fetch, fetches, fetched });
fresh!(MentalExt4 { told, goal, joins, ver });
fresh!(Ext8 { pool, ver, day });
inplace!(Measures { uses, bites, meals, drinks, warm, ate_last, met, stranger_days, trips, visiting, fire_days, pred_days, cold_days, today, stranger_today, flee_mind, fed_g, lit, lit_failed, day } skip { fed_meat_kj, fed_water_ml });
impl Ck for Sim {
    fn ck(&mut self, c: &mut Cx) {
        self.w.ck(c); self.folk.ck(c); self.meas.ck(c);
        // Note 04's added state, only for a mode that uses it.
        if self.setup.uses4() {
            self.w.ext2.ck(c);
            for v in self.folk.iter_mut() { v.ext2.ck(c); v.p.m.found_empty.ck(c); }
        }
        // Note 05's measure split, only for a mode that uses it.
        if self.setup.fedsplit { self.meas.fed_meat_kj.ck(c); self.meas.fed_water_ml.ck(c); }
        // Note 06's added state (births, winter), only for a mode that uses it: the world's, each
        // slot's village, and the measures of people whose slots were taken by newborns.
        if self.setup.uses6() { self.w.ext3.ck(c); self.home.ck(c); self.gen.ck(c); }
        // Note 07's added state (measures; the storers' and fire-tenders' memory), only then.
        if self.setup.uses7() { self.w.ext4.ck(c); for v in self.folk.iter_mut() { v.ext3.ck(c); } }
        // (`lakes2`: walks round water, only then, so earlier note 07 files still read.)
        if self.setup.sw.lakes2 { self.w.ext4.walk.ck(c); }
        // Note 08's added state (the store's shared knowledge), only for a mode that uses it.
        if self.setup.uses8() { self.x8.ck(c); for v in self.folk.iter_mut() { v.ext4.ck(c); } }
        // Note 09's added state (refused walks, children kept close, fetching), only then.
        // (`stall`, a body rule in every mode.)
        self.w.stall.ck(c); self.w.stalls.ck(c); self.w.stall_w.ck(c);
        if self.setup.uses9() { self.w.x9.ck(c); for v in self.folk.iter_mut() { v.ext5.ck(c); } }
        // Note 11's added state (turned walks, the shore, desperate floors' sources), only then.
        if self.setup.uses11() { self.w.x11.ck(c); for v in self.folk.iter_mut() { v.ext6.ck(c); } }
        // Note 12's added state (children brought to food), only then.
        if self.setup.uses12() { self.w.x12.ck(c); }
        // Note 14's added state (the hunger-exposure measure), only then.
        if self.setup.uses13() { self.x13.ck(c); }
        // Note 16's added state (cue-keyed fear, evenings at the hut), only then.
        if self.setup.uses16() { self.x16.ck(c); for v in self.folk.iter_mut() { v.ext7.ck(c); } }
        // Note 17's added state (disgust and guilt, eating by season and part of the day), only then.
        if self.setup.uses17() { self.x17.ck(c); for v in self.folk.iter_mut() { v.ext8.ck(c); } }
        // Note 18's added state (belief-fast3), only then.
        if self.setup.uses18() { for v in self.folk.iter_mut() { v.ext9.ck(c); } }
        // Decision 22.11's added state (`forage1`), only for a mode that uses it.
        if self.setup.uses_forage() { self.xf.ck(c); for v in self.folk.iter_mut() { v.ext10.ck(c); } }
        // The follow-ups' added state (`nuttell`, `herdtell`, `teach`), only for a mode that uses it.
        if self.setup.uses_teach() { self.xt.ck(c); for v in self.folk.iter_mut() { v.ext11.ck(c); } }
        // `words2`'s added state, only for a mode that uses it.
        if self.setup.bridge.words2 { self.xw.ck(c); for v in self.folk.iter_mut() { v.ext12.ck(c); } }
        // `words3`'s added state, only for a mode that uses it.
        if self.setup.bridge.words3 { self.xw3.ck(c); for v in self.folk.iter_mut() { v.ext13.ck(c); } }
        // `store7`'s added state, only for a mode that uses it.
        if self.setup.bridge.store7 { self.xs7.ck(c); for v in self.folk.iter_mut() { v.ext14.ck(c); } }
        // `made1`'s added state, only for a mode that uses it.
        if self.setup.bridge.made1 { self.xm1.ck(c); for v in self.folk.iter_mut() { v.ext15.ck(c); } }
        // `harm2`'s added state, only for a mode that uses it.
        if self.setup.bridge.harm2 { for v in self.folk.iter_mut() { v.ext16.ck(c); } }
        // Decision 24's added state (`wild::vital`), only for a mode that uses it.
        if self.setup.sw.d24 & super::vital::BIRTH24 != 0 { self.w.d24.ck(c); }
        if self.setup.sw.d24 & super::vital::ILL24 != 0 { self.w.d24.ill.ck(c); }
        if self.setup.sw.d24 & super::vital::ACCID24 != 0 { self.w.d24.accid.ck(c); }
        if self.setup.sw.d24 & super::vital::EMIG24 != 0 { self.w.d24.left.ck(c); }
        if self.setup.sw.d24 & super::germs::GERMS22 != 0 { self.w.g22.ck(c); }
        // `wood3`'s added state, only for a mode that uses it.
        if self.setup.bridge.wood3 { self.xwd3.ck(c); for v in self.folk.iter_mut() { v.ext17.ck(c); } }
        // (WO23: contests, only with `aggr`.)
        if self.setup.uses_aggr() {
            // (Its own layout version first, so a checkpoint from an older WO23 build is refused by
            // name, not by a hash that disagrees.)
            let mut v = AGGR_LAYOUT; v.ck(c);
            if c.reading && v != AGGR_LAYOUT && v != 0xa66e_0002 { c.fail(&format!("WO23 contest state layout {v:#x}; this build reads {AGGR_LAYOUT:#x} and 0xa66e0002")); return; }
            self.xa.ck(c); self.w.x_aggr.ck(c); for v in self.folk.iter_mut() { v.ext_aggr.ck(c); }
            if v == AGGR_LAYOUT { self.w.x_tally.ck(c); } else { self.w.x_tally.clear(); }
        }
        // (Decision 25, `stand`: who lies on the ground, only then.)
        if self.setup.sw.fuelwet { self.w.x_wet.ck(c); }
        if self.setup.sw.stand { self.w.x_stand.ck(c); for v in self.folk.iter_mut() { v.scene.stand.ck(c); } }
        // (`larder8`'s and `stage2`'s added state, each only for a mode that uses it.)
        if self.setup.bridge.larder8 { self.xl8.ck(c); }
        if self.setup.bridge.stage2 { self.xs2.ck(c); }
        if self.setup.bridge.larder8 || self.setup.bridge.stage2 { for v in self.folk.iter_mut() { v.ext18.ck(c); } }
        // (`pilotweigh`'s spreads, only for a mode that uses it.)
        if self.setup.bridge.pilotweigh { for v in self.folk.iter_mut() { v.ext19.ck(c); } }
        // (`debtsleep`'s sleep debt, only for a mode that uses it.)
        if self.setup.bridge.debt_sleep || self.setup.bridge.night_mind { for v in self.folk.iter_mut() { v.ext20.ck(c); } }
        // (`nightmind`'s body clock.)
        if self.setup.bridge.night_mind { for v in self.folk.iter_mut() { v.ext27.ck(c); } }
        // (Version 8: rest where I stand, and at a known place too, are set when a mind is founded, by
        // whether it's a wanderer, so a newborn in a wanderer's old slot has them where the slot's
        // founding mind hadn't, and the rebuilt run can't give them back: they are saved. Found when
        // `nightmind` went into the game's arm: a run with such a birth reloaded to another hash.)
        if c.ver >= 8 && (self.setup.resthere || self.setup.bridge.night_mind) { for v in self.folk.iter_mut() { v.p.m.cfg.rest_here.ck(c); v.p.m.cfg.rest_at_place.ck(c); } }
        // (`relief`'s last felt needs and counts, only for a mode that uses it.)
        // (`relief2`: the stay, and the links relief owns. Those are set when a mind is founded, by
        // whether it's a wanderer, so a newborn in a wanderer's old slot differs from the slot's
        // founding mind, and the rebuilt run can't give them back.)
        if self.setup.bridge.relief { for v in self.folk.iter_mut() { v.ext21.ck(c); v.p.m.cfg.relief_objs.ck(c); } }
        // (`where`: the same for each mind's K, 0 for a wanderer.)
        // (`wanthere`: the same for what the needs want, empty for a wanderer.)
        if self.setup.wanthere { for v in self.folk.iter_mut() { v.p.m.cfg.want_here.ck(c); } }
        // (`feltthings`: the need nodes, and each stay's things seen.)
        if self.setup.feltthings { for v in self.folk.iter_mut() { v.p.m.cfg.felt_things.ck(c); v.ext24.ck(c); } }
        if self.setup.where_k > 0 { for v in self.folk.iter_mut() { v.p.m.cfg.where_k.ck(c); } }
        if self.setup.bridge.foresee { for v in self.folk.iter_mut() { v.ext22.ck(c); } }
        // (`foresee2`: every need's nights.)
        if self.setup.bridge.foresee2 { for v in self.folk.iter_mut() { v.ext25.ck(c); } }
        // (`wayback`: the light, margin and unknown nights.)
        if self.setup.bridge.wayback { for v in self.folk.iter_mut() { v.ext26.ck(c); } }
        // (`firechoice`: who knows how to light a fire, and the counts.)
        if self.setup.bridge.fire_choice { for v in self.folk.iter_mut() { v.ext23.ck(c); } }
        // (`emptyfade`'s state in the minds, only for a mode that uses it: each note's tick and
        // season band, and the learnt half-lives. `found_empty` itself is saved with `empty`.)
        if self.setup.emptyfade { for v in self.folk.iter_mut() { v.p.m.empty_at.ck(c); v.p.m.fade_h.ck(c); } }
        // (Bug 84, version 4: the tick of each mind's last look for empty spots, read early in its
        // next think, set there only with `empty` (`Config::empty_memory`). An older file's minds take
        // their last think's tick with it, when it was last set, and 0 without, as it always is.)
        if self.setup.emptyfade {
            if c.ver >= 4 { for v in self.folk.iter_mut() { v.p.m.fade_now.ck(c); } }
            else if c.reading { for v in self.folk.iter_mut() { let m = &mut v.p.m; m.fade_now = if m.cfg.empty_memory { m.last_think.unwrap_or(0) } else { 0 }; } }
        }
        // (`sightempty`'s state in the minds, only for a mode that uses it: each note's weight.)
        if self.setup.sightempty { for v in self.folk.iter_mut() { v.p.m.empty_w.ck(c); } }
        // (A villager's mind keeps its own clock, read after it: what it remembers is held against that.)
        if c.reading { for v in &self.folk { c.sound(|| crate::long::sound::villager(&v.p, v.mental.tick())); } }
    }
    fn blank() -> Option<Self> { None }
}

fn spec_ck(s: &mut Spec, c: &mut Cx) { s.mode.ck(c); s.seed.ck(c); s.days.ck(c); }

fn check(b: &[u8]) -> u64 { let mut k = Check::new(b.len() as u64); k.feed(b); k.finish() }

/// `check`, fed as the bytes go by (the total length is known first, from a sizing pass).
struct Check { h: u64, part: [u8; 8], n: usize }
impl Check {
    fn new(len: u64) -> Check { Check { h: mix(0x3a1d_c4ec_0b17_f11e ^ len), part: [0; 8], n: 0 } }
    fn feed(&mut self, mut b: &[u8]) {
        while !b.is_empty() {
            let k = (8 - self.n).min(b.len());
            self.part[self.n..self.n + k].copy_from_slice(&b[..k]);
            self.n += k; b = &b[k..];
            if self.n == 8 { self.h = mix(self.h ^ u64::from_le_bytes(self.part)); self.part = [0; 8]; self.n = 0; }
        }
    }
    fn finish(mut self) -> u64 { if self.n > 0 { self.h = mix(self.h ^ u64::from_le_bytes(self.part)); } self.h }
}

/// The body (spec, time, state, the caller's numbers) through a writer.
fn body(s: &mut Sim, extra: &[i64], c: &mut Cx) {
    let mut sp = s.spec.clone(); spec_ck(&mut sp, c);
    let mut t = s.w.t; t.ck(c);
    s.studies_in();
    s.ck(c);
    s.studies_out();
    let mut ex = extra.to_vec(); ex.ck(c);
    c.finish();
}

/// Save a run between ticks, with the caller's own numbers, as a stream into `out`: the file is
/// never held whole (R4 S1). The body is written twice: once to size it (the header gives its
/// length, and the check starts from the total), then into `out`, `SPILL` bytes at a time. No
/// tick runs in between, so both passes write the same state. Returns the writer and the bytes
/// written.
pub fn save_to<W: std::io::Write + 'static>(s: &mut Sim, extra: &[i64], out: W) -> std::io::Result<(W, u64)> { save_to_version(s, extra, out, VERSION) }

/// `save`, in an older version this build still reads (`VERSION_OLDEST`..=`VERSION`): a version 2
/// file is the one earlier builds wrote, byte for byte (with the counters of a run that records
/// them, else a blank set for each mind). For tests and for handing a file to an older build.
pub fn save_version(s: &mut Sim, extra: &[i64], ver: u32) -> Vec<u8> {
    assert!((VERSION_OLDEST..=VERSION).contains(&ver), "format version {ver} isn't written by this build");
    assert!(ver >= 6 || !s.setup.bridge.here_walk, "a version {ver} file comes from a build without herewalk: save a run with noherewalk");
    assert!(ver >= 7 || !s.setup.sw.plants4, "a version {ver} file comes from a build without plants4: save a run with noplants4");
    save_to_version(s, extra, Vec::new(), ver).expect("writing to memory").0
}

fn save_to_version<W: std::io::Write + 'static>(s: &mut Sim, extra: &[i64], out: W, ver: u32) -> std::io::Result<(W, u64)> {
    use std::cell::RefCell;
    use std::rc::Rc;
    let mut sizing = Cx::streaming(Box::new(|_| {})).in_form(form_of(ver)).of_version(ver);
    body(s, extra, &mut sizing);
    let n = sizing.spilled;
    drop(sizing);
    let total = 8 + 4 + 8 + n + 8;
    let hash = if ver < 5 { crate::mind::hashed_as_before_report(|| s.state_hash()) } else { s.state_hash() };
    // (The writer, the check, and the first error, shared with the body writer's hand-on.)
    let sink: Rc<RefCell<(W, Check, Option<std::io::Error>)>> = Rc::new(RefCell::new((out, Check::new(total), None)));
    let put = |k: &Rc<RefCell<(W, Check, Option<std::io::Error>)>>, b: &[u8]| {
        let mut k = k.borrow_mut();
        k.1.feed(b);
        if k.2.is_none() { if let Err(e) = k.0.write_all(b) { k.2 = Some(e); } }
    };
    let mut head = Vec::with_capacity(20);
    head.extend_from_slice(MAGIC); head.extend_from_slice(&ver.to_le_bytes()); head.extend_from_slice(&n.to_le_bytes());
    put(&sink, &head);
    let k2 = sink.clone();
    let mut c = Cx::streaming(Box::new(move |b: &[u8]| put(&k2, b))).in_form(form_of(ver)).of_version(ver);
    body(s, extra, &mut c);
    let got = c.spilled;
    drop(c);
    if got != n { return Err(std::io::Error::other(format!("the body came out {got} bytes, sized at {n}"))); }
    put(&sink, &hash.to_le_bytes());
    let (mut w, k, e) = Rc::try_unwrap(sink).ok().expect("the hand-on is gone").into_inner();
    if let Some(e) = e { return Err(e); }
    w.write_all(&k.finish().to_le_bytes())?;
    Ok((w, total + 8))
}

/// Save a run between ticks, with the caller's own numbers (the whole file, as `save_to` writes it).
pub fn save(s: &mut Sim, extra: &[i64]) -> Vec<u8> { save_to(s, extra, Vec::new()).expect("writing to memory").0 }

/// Save into a file as `save_to` streams it, through a temporary file renamed into place (so a
/// crash leaves the old file or the new one, never half of one). Returns the bytes written.
pub fn save_file(s: &mut Sim, extra: &[i64], path: &std::path::Path) -> std::io::Result<u64> {
    let tmp = path.with_extension(format!("{}.tmp", path.extension().and_then(|e| e.to_str()).unwrap_or("")));
    let f = std::io::BufWriter::with_capacity(1 << 16, std::fs::File::create(&tmp)?);
    let (f, n) = save_to(s, extra, f)?;
    let f = f.into_inner().map_err(|e| e.into_error())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)?;
    if let Some(d) = path.parent() { if let Ok(d) = std::fs::File::open(d) { let _ = d.sync_all(); } }
    Ok(n)
}

/// A loaded checkpoint.
pub struct Loaded { pub sim: Sim, pub extra: Vec<i64>, pub hash: u64 }
/// Why a file was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused(pub String);
impl std::fmt::Display for Refused { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "checkpoint refused: {}", self.0) } }

pub fn load(b: &[u8]) -> Result<Loaded, Refused> { load_owned(b.to_vec()) }

/// `load`, taking the file (its body is read in place, not copied out). A file that carries the
/// study counters (a run that recorded them) goes on recording them.
pub fn load_owned(b: Vec<u8>) -> Result<Loaded, Refused> { load_with(b, false) }

/// `load_owned`, with the study recorder on (`Sim::record_studies`) whatever the file: the
/// counters it carries (a version 2 file's always) are kept, and counting goes on from there.
pub fn load_studies(b: Vec<u8>) -> Result<Loaded, Refused> { load_with(b, true) }

/// What the world and the villagers index by, where a damaged file has it point nowhere. (Each place here crashed in a
/// long run of `tests/damaged_minds.rs`. The minds' own are checked as they are read, in `long::sound`.)
fn astray(sim: &Sim) -> Option<&'static str> {
    let (n, sw, m) = (sim.w.bodies.len(), &sim.w.sw, &sim.meas);
    // Each child's carer, and the one sent to fetch it: a body that is there, or nobody.
    let someone = |on: bool, v: &[u32]| (v.len() == n || (!on && v.is_empty())) && v.iter().all(|&b| b == super::world::NOBODY || (b as usize) < n);
    if !someone(sw.births, &sim.w.ext3.carer) || !someone(sw.orphans, &sim.w.x9.fetch) { return Some("a carer who isn't there"); }
    // What is counted for each person.
    let each = [m.uses.len(), m.bites.len(), m.meals.len(), m.drinks.len(), m.warm.len(), m.ate_last.len(), m.stranger_days.len(), m.trips.len(), m.visiting.len(), m.fire_days.len(),
        m.pred_days.len(), m.cold_days.len(), m.today.len(), m.stranger_today.len(), m.flee_mind.len(), m.fed_g.len(), m.lit.len(), m.lit_failed.len()];
    if each.iter().any(|&l| l != n) || m.fed_meat_kj.len() != m.fed_water_ml.len() || !(m.fed_meat_kj.is_empty() || m.fed_meat_kj.len() == n) { return Some("counts for other people than are there"); }
    // The season a visit for food is remembered under.
    let bands = super::forage::SEASONS;
    if sim.folk.iter().any(|v| v.ext10.band as usize >= bands || v.ext10.visit.2 as usize >= bands) { return Some("a season there isn't"); }
    // The things in its mind a villager's bridge remembers: nodes its mind has, or none.
    let known = |v: &Villager| {
        let (n, none) = (crate::think::Form::len(&v.p.m.store) as u32, u32::MAX);
        let (stay, night, way) = (&v.ext21, &v.ext22, &v.ext26);
        [stay.at, night.slept, way.then_at, way.hold].iter().all(|&u| u < n || u == none) && (night.at < n || night.at >= none - 1)
            && v.ext7.cues.iter().map(|x| x.0).chain(v.ext7.recent.iter().map(|x| x.0)).chain(v.ext9.seen.iter().map(|x| x.0)).chain(stay.there.iter().map(|x| x.1))
                .chain(night.exp.iter().map(|x| x.0)).chain(v.ext24.seen.iter().map(|x| x.1)).chain(v.ext25.exp.iter().map(|x| x.0)).all(|u| u < n)
            && stay.there.iter().map(|x| x.0).chain(v.ext24.seen.iter().map(|x| x.0)).all(|k| (k as usize) < super::bridge::RELIEF_NEEDS)
    };
    if !sim.folk.iter().all(known) { return Some("a memory of a thing its mind hasn't got"); }
    // The places it knows: each one's thing, dry thing and bush in its picture of the world, or none yet.
    let placed = |v: &Villager| {
        let (things, bushes, none) = (v.scene.things.len() as u32, v.scene.village.as_ref().map_or(0, |x| x.bushes.len() as u32), u32::MAX);
        v.mental.known.iter().all(|k| [(k.ti, things), (k.tj, things), (k.bi, bushes)].iter().all(|&(i, n)| i < n || i == none) && (k.kind != crate::people::world::Kind::Berry.k() || v.scene.village.is_some()))
    };
    if !sim.folk.iter().all(placed) { return Some("a place whose thing isn't in its picture of the world"); }
    None
}

fn load_with(b: Vec<u8>, studies: bool) -> Result<Loaded, Refused> {
    let no = |s: &str| Err(Refused(s.to_string()));
    if b.len() < 36 { return no("shorter than a header"); }
    if &b[..8] != MAGIC { return no("not a stand-in world checkpoint"); }
    let ver = u32::from_le_bytes(b[8..12].try_into().unwrap());
    if !(VERSION_OLDEST..=VERSION).contains(&ver) { return Err(Refused(format!("format version {ver}, this build reads {VERSION_OLDEST} to {VERSION}"))); }
    let n = u64::from_le_bytes(b[12..20].try_into().unwrap());
    if n != (b.len() - 36) as u64 { return Err(Refused(format!("body of {} bytes where the header says {n} (truncated or padded)", b.len() as i64 - 36))); }
    let end = b.len() - 8;
    if check(&b[..end]) != u64::from_le_bytes(b[end..].try_into().unwrap()) { return no("its check doesn't match (corrupted)"); }
    let hash = u64::from_le_bytes(b[end - 8..end].try_into().unwrap());
    let form = form_of(ver);
    let mut c = Cx::reader_in(b, 20, end - 8).in_form(form).of_version(ver);
    let mut spec = Spec::new("", 0, 0);
    spec_ck(&mut spec, &mut c);
    if c.bad() { return Err(Refused(format!("the spec doesn't read: {}", c.error().unwrap_or("")))); }
    let mut t = 0u64; t.ck(&mut c);
    // (A spec that doesn't build is refused, not a panic.)
    let built = std::panic::catch_unwind(|| Sim::build_made(&spec, ver));
    let Ok(mut sim) = built else { return no("its spec doesn't build") };
    // (Version 6: a file from before `herewalk` goes on without it, as it was saved; version 7,
    // the same for `plants4`: `Sim::build_made`.)
    sim.ck(&mut c);
    // (The recorder: on if asked, or if this file's run recorded; `FORM_DENSE` files hold
    // counters for every mind, recorded or not, so only the asking counts for them.)
    let recorded = form >= crate::long::ck::FORM && sim.folk.iter().any(|v| v.p.s5.as_ref().and_then(|x| x.chains.as_ref()).is_some_and(|c| c.study.is_some()));
    sim.studies_on = studies || recorded;
    sim.studies_out();
    let mut extra: Vec<i64> = vec![]; extra.ck(&mut c);
    if c.bad() { return Err(Refused(format!("the state doesn't read: {}", c.error().unwrap_or("")))); }
    if !c.at_end() { return no("bytes left over after the state"); }
    if sim.w.t != t { return no("its time disagrees with its world"); }
    if sim.w.bodies.len() != sim.folk.len() { return no("its bodies and minds disagree"); }
    if let Some(why) = astray(&sim) { return no(why); }
    sim.w.reindex();
    let got = if ver < 5 { crate::mind::hashed_as_before_report(|| sim.state_hash()) } else { sim.state_hash() };
    if got != hash { return Err(Refused(format!("the loaded run's hash {got:#018x} isn't the saved {hash:#018x}"))); }
    Ok(Loaded { sim, extra, hash })
}
