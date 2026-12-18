//! Round 2, stage 5 (9.7): **theory of mind.** A person models each other person on that
//! person's entity node: where they will be when (a schedule by time of day), where they go next
//! from where they are (a sequence of places), what they are after there (the kind of thing the
//! place holds, in the observer's own map), what they know (from what they ask and say), and what
//! they will say (what I believe myself). Every part is a prediction learnt from this mind's own
//! watching and hearing: sightings in sight now (`Report::now`), placed in its own learnt places,
//! at its own sensed time of day (`api::tod_of`), and utterances that reached it.
//!
//! **A broken prediction about a person is a surprise** (`Check`): the person comes to mind, and
//! (with `fluency` on) it is evidence about them, as an episode is: a broken prediction cools the
//! feeling a little, a kept one warms it a little (familiarity breeds liking: Zajonc 1968; a
//! mismatch is "not like us": the Culture section of decisions 09). The same rule for everyone;
//! there is no label for anyone. `Model::odd` is the running share of broken predictions about a
//! person: what "not like us" is, as a number, for measures only.
//!
//! Hand-written (listed in the stage note): the schedule's shape (3 places per time of day, votes
//! of 1 a sighting, a vote on a change of place or every `VOTE_GAP` ticks, fading by 1/8 a night),
//! when a prediction is confident enough to be checked (`MIN_VOTES`, half the votes), checking
//! each person's whereabouts at most once per time of day per day, the back-off to "people in
//! general" (the sum of my models) for someone I have no schedule for, false consensus for
//! knowledge (I expect others to know what I know, until I have heard them ask), and the evidence
//! per check (`EV_PREDICT`).

use super::api::TOD_N;
use std::hash::{Hash, Hasher};

pub const CH_WHERE: usize = 0;
pub const CH_NEXT: usize = 1;
pub const CH_KNOWS: usize = 2;
pub const CH_SAYS: usize = 3;
pub const CHANNELS: usize = 4;
pub const CH_NAMES: [&str; CHANNELS] = ["where", "next", "knows", "says"];
/// Habits stage D (12.17, `S5Config::judged`): "they come to me", for someone I feel close to. Kept
/// apart from the four channels (in `Model::close`) so that minds without it hash as before.
pub const CH_CLOSE: usize = CHANNELS;

/// A prediction is checked when the schedule holds at least this many votes for that time, and
/// the top place has at least half of them.
pub const MIN_VOTES: i32 = 3;
/// A sighting votes when the person is at a new place, or every this many ticks at the same one.
pub const VOTE_GAP: u32 = 10;
/// Evidence about a person (thousandths of an event, as `person::EV_*`) for each prediction kept
/// (warmth up) or broken (warmth down): a tenth of an event, a seventh of a piece of gossip.
pub const EV_PREDICT: i32 = 100;
/// Round 3 (11.3 B, provisional; `S5Config::fluency_bound`): the bounded fluency rule. Each pair's
/// fluency evidence (kept, and broken, kept apart) **saturates**: a check adds
/// `EV_PREDICT × (FLU_MAX − so far) / FLU_MAX`, and what is held fades each night as all evidence
/// about a person does (`person::REP_KEEP`). `FLU_MAX` is half the baseline's weight
/// (`person::REP_W`), so fluency alone can carry a feeling at most a third of the way from its
/// baseline (r / (r + W) = 1/3). At most `FLU_DAY` checks a pair count a day (half an event's
/// worth at most), and only a check that could have failed counts (not seeing again someone who
/// has stood in view all along). Hand-written, set before any run (listed in the stage note).
pub const FLU_MAX: i32 = 5_000;
pub const FLU_DAY: u8 = 5;
/// The bounded rule's bookkeeping for one other person: fluency evidence held (kept, broken), and
/// the day (+1) and count of checks counted that day.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct Flu { pub r: i32, pub s: i32, pub day: u32, pub n: u8 }
impl Flu {
    /// The evidence one check adds (thousandths of an event), and record it; 0 past today's cap.
    pub fn take(&mut self, kept: bool, day: u32) -> i32 {
        if self.day != day { self.day = day; self.n = 0; }
        if self.n >= FLU_DAY { return 0; }
        self.n += 1;
        let held = if kept { &mut self.r } else { &mut self.s };
        let ev = EV_PREDICT * (FLU_MAX - *held).max(0) / FLU_MAX;
        *held += ev;
        ev
    }
    pub fn night(&mut self, keep: i64) { self.r = (self.r as i64 * keep / 1000) as i32; self.s = (self.s as i64 * keep / 1000) as i32; }
}
/// A broken prediction brings the person to mind this strongly.
pub const SURPRISE_CUE: i32 = 300;

/// Votes for up to 3 values: (value, weight), strongest first after each vote.
pub type Votes = [(i16, i16); 3];
pub fn vote(v: &mut Votes, x: i16) {
    if let Some(e) = v.iter_mut().find(|e| e.1 > 0 && e.0 == x) { e.1 = e.1.saturating_add(1); }
    else { let k = (0..3).min_by_key(|&k| (v[k].1, k)).unwrap(); let w = v[k].1; v[k] = (x, w + 1); }
    v.sort_by_key(|e| (std::cmp::Reverse(e.1), e.0));
}
pub fn total(v: &Votes) -> i32 { v.iter().map(|e| e.1 as i32).sum() }
/// The top value if confident (`MIN_VOTES`, at least half).
pub fn confident(v: &Votes) -> Option<i16> { let t = total(v); (t >= MIN_VOTES && v[0].1 as i32 * 2 >= t).then_some(v[0].0) }
fn fade(v: &mut Votes) { for e in v.iter_mut() { e.1 -= e.1 / 8 + (e.1 == 1) as i16; } }

/// One mind's model of one other person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    /// Where, by time of day: my place index, or −1 (seen away from any place of mine).
    pub sched: [Votes; TOD_N],
    /// Where next, from a place: (from, votes over the next place).
    pub next: Vec<(i16, Votes)>,
    /// What they are after, by time of day: the kind of thing the place holds in my map (−1 none).
    pub want: [Votes; TOD_N],
    /// Where I last saw them (my place index, −1 none) and when I last voted.
    pub place: i16, pub voted: u32, pub seen: bool,
    /// The day (+1) each time of day's whereabouts was last checked.
    pub checked: [u32; TOD_N],
    /// Things (landmark words, or `WATER`) I have heard them ask about: they don't know these.
    pub asked: Vec<u32>,
    /// Predictions kept and broken, by channel; and the running share broken (per mille).
    pub hits: [u32; CHANNELS], pub misses: [u32; CHANNELS], pub odd: i32,
    /// Stage D (`CH_CLOSE`): kept and broken (hashed only once there is one).
    pub close: [u32; 2],
}
pub const WATER: u32 = u32::MAX - 1;
/// A model of someone never seen, asked about or checked: every model starts so.
pub static UNTOUCHED: Model = Model { sched: [[(-1, 0); 3]; TOD_N], next: Vec::new(), want: [[(-1, 0); 3]; TOD_N], place: -1, voted: 0, seen: false, checked: [0; TOD_N], asked: Vec::new(), hits: [0; CHANNELS], misses: [0; CHANNELS], odd: 0, close: [0; 2] };
impl Default for Model {
    fn default() -> Self { UNTOUCHED.clone() }
}

/// One mind's models of everyone (a slot each), held sparse (R4 S4): most stay untouched for a
/// whole run, so only the others are kept, by slot. An untouched model is a fixed point of every
/// update that runs on all of them (`Model::night`), so leaving it out changes nothing; reads of
/// one not held give `UNTOUCHED`. Hashing and checkpoints see every slot, as the dense list.
#[derive(Clone, Debug, Default)]
pub struct Models { n: usize, held: Vec<(u32, Model)> }
impl Models {
    pub fn new(n: usize) -> Models { Models { n, held: vec![] } }
    pub fn len(&self) -> usize { self.n }
    pub fn is_empty(&self) -> bool { self.n == 0 }
    /// Models held (touched).
    pub fn touched(&self) -> usize { self.held.len() }
    fn at(&self, j: usize) -> Result<usize, usize> { self.held.binary_search_by_key(&(j as u32), |x| x.0) }
    pub fn get(&self, j: usize) -> Option<&Model> { if j >= self.n { return None; } Some(match self.at(j) { Ok(i) => &self.held[i].1, Err(_) => &UNTOUCHED }) }
    /// The model of slot `j`, held from now on (`None` past the end).
    pub fn get_mut(&mut self, j: usize) -> Option<&mut Model> {
        if j >= self.n { return None; }
        let i = match self.at(j) { Ok(i) => i, Err(i) => { self.held.insert(i, (j as u32, UNTOUCHED.clone())); i } };
        Some(&mut self.held[i].1)
    }
    /// Slot `j`'s model back to untouched.
    pub fn reset(&mut self, j: usize) { if let Ok(i) = self.at(j) { self.held.remove(i); } }
    /// Every slot's model, in slot order (untouched ones too).
    pub fn iter(&self) -> impl Iterator<Item = &Model> + '_ { (0..self.n).map(move |j| &self[j]) }
    /// The models held, as (slot, model), in slot order.
    pub fn held(&self) -> impl Iterator<Item = (usize, &Model)> + '_ { self.held.iter().map(|(j, m)| (*j as usize, m)) }
    /// A night for every model (an untouched one stays untouched, and one faded back to untouched
    /// is let go).
    pub fn night(&mut self) { for (_, m) in self.held.iter_mut() { m.night(); } self.held.retain(|x| x.1 != UNTOUCHED); }
    /// From a dense list (every slot).
    pub fn from_dense(v: Vec<Model>) -> Models { let n = v.len(); Models { n, held: v.into_iter().enumerate().filter(|x| x.1 != UNTOUCHED).map(|(j, m)| (j as u32, m)).collect() } }
    pub fn shrink(&mut self) { self.held.shrink_to_fit(); for (_, m) in self.held.iter_mut() { m.next.shrink_to_fit(); m.asked.shrink_to_fit(); } }
}
impl std::ops::Index<usize> for Models {
    type Output = Model;
    fn index(&self, j: usize) -> &Model { self.get(j).expect("a model past the last slot") }
}
impl std::ops::IndexMut<usize> for Models {
    fn index_mut(&mut self, j: usize) -> &mut Model { self.get_mut(j).expect("a model past the last slot") }
}
impl PartialEq for Models { fn eq(&self, o: &Models) -> bool { self.n == o.n && self.iter().eq(o.iter()) } }
impl Eq for Models {}
impl Hash for Model {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.sched.hash(h); h.write_u64(self.next.len() as u64); for x in &self.next { x.hash(h); } self.want.hash(h);
        self.place.hash(h); self.voted.hash(h); self.seen.hash(h); self.checked.hash(h); self.asked.hash(h); self.hits.hash(h); self.misses.hash(h); self.odd.hash(h);
        if self.close != [0; 2] { self.close.hash(h); }
    }
}
impl Model {
    pub fn checks(&self) -> u32 { self.hits.iter().sum::<u32>() + self.misses.iter().sum::<u32>() }
    /// Record a kept (`true`) or broken prediction on a channel.
    pub fn check(&mut self, ch: usize, kept: bool) {
        if ch == CH_CLOSE { self.close[!kept as usize] += 1; } else if kept { self.hits[ch] += 1; } else { self.misses[ch] += 1; }
        self.odd += ((if kept { 0 } else { 1000 }) - self.odd) / 8;
    }
    pub fn next_votes(&self, from: i16) -> Option<&Votes> { self.next.iter().find(|x| x.0 == from).map(|x| &x.1) }
    /// A sighting at place `p` (−1 none) at time of day `t`, the thing held there `kind` (−1 none).
    /// Returns the next-place prediction it tested, if any: Some(kept).
    pub fn sighting(&mut self, p: i16, t: usize, kind: i16, tick: u32) -> Option<bool> {
        let mut tested = None;
        if p != self.place && self.place >= 0 && p >= 0 {
            if let Some(n) = self.next_votes(self.place).and_then(confident) { tested = Some(n == p); }
            let from = self.place;
            match self.next.iter_mut().find(|x| x.0 == from) { Some(x) => vote(&mut x.1, p), None => { if self.next.len() < 24 { let mut v = [(-1, 0); 3]; vote(&mut v, p); self.next.push((from, v)); self.next.sort_by_key(|x| x.0); } } }
        }
        if !self.seen || p != self.place || tick >= self.voted + VOTE_GAP {
            vote(&mut self.sched[t], p); vote(&mut self.want[t], kind);
            self.voted = tick;
        }
        if p >= 0 { self.place = p; }
        self.seen = true;
        tested
    }
    pub fn night(&mut self) {
        for v in self.sched.iter_mut().chain(self.want.iter_mut()) { fade(v); }
        for x in self.next.iter_mut() { fade(&mut x.1); }
        self.next.retain(|x| total(&x.1) > 0);
    }
    pub fn bytes(&self) -> usize { std::mem::size_of::<Model>() + self.next.len() * 14 + self.asked.len() * 4 }
}

/// "People in general" at a time of day: the sum of my schedules for everyone (the back-off for
/// someone I have no schedule for yet).
pub fn pooled(models: &Models, t: usize, skip: usize) -> Votes {
    let mut acc: Vec<(i16, i32)> = vec![];
    // (An untouched model has no votes: only the held ones can add any, in slot order.)
    for (j, m) in models.held() {
        if j == skip { continue; }
        for &(p, w) in &m.sched[t] { if w > 0 { match acc.iter_mut().find(|x| x.0 == p) { Some(x) => x.1 += w as i32, None => acc.push((p, w as i32)) } } }
    }
    acc.sort_by_key(|x| (std::cmp::Reverse(x.1), x.0));
    let mut v: Votes = [(-1, 0); 3];
    let rest: i32 = acc.iter().skip(2).map(|x| x.1).sum();
    for (k, x) in acc.iter().take(2).enumerate() { v[k] = (x.0, x.1.min(i16::MAX as i32) as i16); }
    // The rest, lumped, so a scattered "people in general" is not confident.
    if rest > 0 { v[2] = (i16::MIN, rest.min(i16::MAX as i32) as i16); }
    v
}

/// Where I predict person `j` to be at time of day `t`: their own schedule if I have one for that
/// time, else people in general. (place, from their own schedule?)
pub fn predict_where(models: &Models, j: usize, t: usize) -> Option<(i16, bool)> {
    let own = &models[j].sched[t];
    if total(own) >= MIN_VOTES { return confident(own).map(|p| (p, true)); }
    confident(&pooled(models, t, j)).filter(|&p| p != i16::MIN).map(|p| (p, false))
}
