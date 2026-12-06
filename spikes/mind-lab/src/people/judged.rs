//! Habits stage D (decision 12.17): **feeling judged, with no hand-written reaction.** Nothing here
//! says what a judged person does, and there is no shame drive. Being judged reaches a mind only
//! through what it already has: its models of others (theory of mind, `tom`), their prediction
//! errors, and what is said about it (`S5Config::judged`).
//!
//! - **Less close than I believed.** A person I feel close to (my warmth for them at least
//!   `CLOSE_AT`) whom I saw today, I expect to come to me: by their own move, to within talking
//!   distance (`world::TALK`: they got nearer to where I am, so my own walking up to them doesn't
//!   count), or by speaking to me (addressed to me, not a shout). Each night, for each such
//!   person, that prediction is checked (`tom::CH_CLOSE`). A broken one is a surprise (they come
//!   to mind). (Review D, H2: it is not fluency evidence, so kept checks don't warm the feeling;
//!   and the same check for people I'm *not* close to is counted, as a null, never used.)
//! - **Others acting against my model of them**: already a prediction error (`tom`'s channels).
//! - **Talk about me.** Gossip about me that I overhear is checked against what I expect them to
//!   say of me: what I feel for them (I expect others to feel about me as I do about them, as I
//!   expect them to know what I know). A broken one is a surprise; (review D, M1) not fluency
//!   evidence either, so a disliked person speaking badly of me doesn't warm me to them.
//!
//! Hand-written (listed in the stage D note): `CLOSE_AT`, "came to me", one check a person a
//! night, and the expectation that others feel about me as I feel about them.

use super::person::Person;
use super::world::d2;
use std::hash::Hash;

/// I believe someone is close to me when my warmth for them is at least this.
pub const CLOSE_AT: i32 = 300;

/// What I noticed today of who came to me (`S5Config::judged`).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Judged {
    pub seen: Vec<bool>,
    pub came: Vec<bool>,
    /// Where I last saw each person (−1: not seen), to tell their move from mine.
    pub last_xy: Vec<(i32, i32)>,
    /// Measures (counts of what happened to this mind; hashed with the rest): closeness checks
    /// kept and broken; the same for people I'm not close to (a null, never used); gossip about
    /// me overheard, kept and broken.
    pub close_kept: u32, pub close_broken: u32, pub null_kept: u32, pub null_broken: u32, pub talk_kept: u32, pub talk_broken: u32,
}

impl Person {
    /// After a think: who I saw, and who came, by their own move, within talking distance.
    pub fn judged_after(&mut self, s: &crate::mind::Sense) {
        let n = self.pnode.len();
        let me = (s.body.x, s.body.y);
        let mut seen: Vec<(usize, i32, i32)> = vec![];
        for p in self.m.last.percepts.iter().filter(|p| self.m.last.now(p)) {
            if let Some(j) = (0..n).find(|&j| j != self.i && self.pnode[j] == p.node) { seen.push((j, p.x, p.y)); }
        }
        let Some(x) = self.s5.as_mut().and_then(|x| x.judged.as_mut()) else { return };
        if x.seen.len() < n { x.seen.resize(n, false); x.came.resize(n, false); }
        if x.last_xy.len() < n { x.last_xy.resize(n, (-1, -1)); }
        let talk2 = super::world::TALK * super::world::TALK;
        for (j, jx, jy) in seen {
            x.seen[j] = true;
            let (px, py) = x.last_xy[j];
            let now = d2(jx, jy, me.0, me.1);
            if px >= 0 && now <= talk2 && now < d2(px, py, me.0, me.1) { x.came[j] = true; }
            x.last_xy[j] = (jx, jy);
        }
    }
    /// Someone spoke to me (addressed to me, not a shout): they came to me.
    pub fn judged_heard(&mut self, a: usize) {
        if let Some(x) = self.s5.as_mut().and_then(|x| x.judged.as_mut()) { if a < x.came.len() { x.came[a] = true; } }
    }
    /// Gossip about me, overheard: checked against what I expect them to say of me.
    pub fn judged_talk(&mut self, a: usize, good: bool) {
        let wm = self.warmth(a);
        if wm.abs() < 200 { return; }
        let kept = (wm > 0) == good;
        if let Some(x) = self.s5.as_mut().and_then(|x| x.judged.as_mut()) { if kept { x.talk_kept += 1; } else { x.talk_broken += 1; } }
        self.s5_surprise(a, super::tom::CH_SAYS, kept);
    }
    /// A night: those I feel close to and saw today, checked: did they come to me? (Those I'm
    /// not close to, counted only.)
    pub fn judged_night(&mut self) {
        let Some(x) = self.s5.as_ref().and_then(|x| x.judged.as_ref()) else { return };
        let checks: Vec<(usize, bool, bool)> = (0..x.seen.len()).filter(|&j| j != self.i && x.seen[j]).map(|j| (j, self.warmth(j) >= CLOSE_AT, x.came[j])).collect();
        for (j, close, came) in checks {
            let x = self.s5.as_mut().unwrap().judged.as_mut().unwrap();
            match (close, came) { (true, true) => x.close_kept += 1, (true, false) => x.close_broken += 1, (false, true) => x.null_kept += 1, (false, false) => x.null_broken += 1 }
            if close { self.s5_surprise(j, super::tom::CH_CLOSE, came); }
        }
        let x = self.s5.as_mut().unwrap().judged.as_mut().unwrap();
        x.seen.iter_mut().for_each(|v| *v = false); x.came.iter_mut().for_each(|v| *v = false);
    }
}
