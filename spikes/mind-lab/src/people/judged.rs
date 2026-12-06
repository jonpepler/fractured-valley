//! Habits stage D (decision 12.17): **feeling judged, with no hand-written reaction.** Nothing here
//! says what a judged person does, and there is no shame drive. Being judged reaches a mind only
//! through what it already has: its models of others (theory of mind, `tom`), their prediction
//! errors, and what is said about it (`S5Config::judged`).
//!
//! - **Less close than I believed.** A person I feel close to (my warmth for them at least
//!   `CLOSE_AT`) whom I saw today, I expect to come to me: to come within talking distance
//!   (`world::TALK`), or speak where I hear. Each night, for each such person, that prediction is
//!   checked (`tom::CH_CLOSE`): kept if they did, broken if they kept away. A broken one is a
//!   surprise as any other is (they come to mind; with fluency on, the feeling cools a little).
//! - **Others acting against my model of them**: already a prediction error (`tom`'s channels).
//! - **Talk about me.** Gossip about me that I overhear is checked against what I expect them to
//!   say of me: what I feel for them (I expect others to feel about me as I do about them, as I
//!   expect them to know what I know). Kept if the sign matches, broken if not (`tom::CH_SAYS`).
//!
//! Hand-written (listed in the stage D note): `CLOSE_AT`, "came to me" (talking distance, or heard),
//! one check a person a night, and the expectation that others feel about me as I feel about them.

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
    /// Measures (counts of what happened to this mind; hashed with the rest): closeness checks
    /// kept and broken; gossip about me overheard, kept and broken.
    pub close_kept: u32, pub close_broken: u32, pub talk_kept: u32, pub talk_broken: u32,
}

impl Person {
    /// After a think: who I saw, and who came within talking distance.
    pub fn judged_after(&mut self, s: &crate::mind::Sense) {
        let n = self.pnode.len();
        let me = (s.body.x, s.body.y);
        let mut near: Vec<(usize, bool)> = vec![];
        for p in self.m.last.percepts.iter().filter(|p| self.m.last.now(p)) {
            if let Some(j) = (0..n).find(|&j| j != self.i && self.pnode[j] == p.node) { near.push((j, d2(p.x, p.y, me.0, me.1) <= super::world::TALK * super::world::TALK)); }
        }
        let Some(x) = self.s5.as_mut().and_then(|x| x.judged.as_mut()) else { return };
        if x.seen.len() < n { x.seen.resize(n, false); x.came.resize(n, false); }
        for (j, close) in near { x.seen[j] = true; if close { x.came[j] = true; } }
    }
    /// Heard someone speak: they came to me (within earshot).
    pub fn judged_heard(&mut self, a: usize) {
        if let Some(x) = self.s5.as_mut().and_then(|x| x.judged.as_mut()) { if a < x.came.len() { x.came[a] = true; } }
    }
    /// Gossip about me, overheard: checked against what I expect them to say of me.
    pub fn judged_talk(&mut self, a: usize, good: bool) {
        let wm = self.warmth(a);
        if wm.abs() < 200 { return; }
        let kept = (wm > 0) == good;
        if let Some(x) = self.s5.as_mut().and_then(|x| x.judged.as_mut()) { if kept { x.talk_kept += 1; } else { x.talk_broken += 1; } }
        self.s5_check(a, super::tom::CH_SAYS, kept, true);
    }
    /// A night: those I feel close to and saw today, checked: did they come to me?
    pub fn judged_night(&mut self) {
        let Some(x) = self.s5.as_ref().and_then(|x| x.judged.as_ref()) else { return };
        let checks: Vec<(usize, bool)> = (0..x.seen.len()).filter(|&j| j != self.i && x.seen[j] && self.warmth(j) >= CLOSE_AT).map(|j| (j, x.came[j])).collect();
        for (j, came) in checks {
            if let Some(x) = self.s5.as_mut().and_then(|x| x.judged.as_mut()) { if came { x.close_kept += 1; } else { x.close_broken += 1; } }
            self.s5_check(j, super::tom::CH_CLOSE, came, true);
        }
        let x = self.s5.as_mut().unwrap().judged.as_mut().unwrap();
        x.seen.iter_mut().for_each(|v| *v = false); x.came.iter_mut().for_each(|v| *v = false);
    }
}
