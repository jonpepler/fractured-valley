//! What is being said, as plain data.
//!
//! A mind chooses to say something. That is kept here as an [`Utterance`]: who says
//! it and to whom, what is meant ([`Meaning`]), how it is said ([`Manner`]), when
//! it began, and the rhythm it takes in the mouth ([`Beat`]). There are no words in
//! it, because nobody in the valley speaks a language: a meaning is all a mind
//! chooses.
//!
//! **Anything can show it.** Sound reads it and mumbles (`fv_sound::voice`). A line
//! over someone's head, a sign, a log or a moving mouth can read the same thing and
//! need nothing of sound: [`Talk`] holds who is saying what now, how far they have
//! got, and what was said lately. This decides nothing about how any of those
//! look.
//!
//! ```
//! use fv_speech::{Intent, Manner, Meaning, Talk, Topic, Utterance};
//! let mut talk = Talk::default();
//! // Body 7 asks body 9 where water is, in tick 100.
//! talk.say(Utterance::new(7, Some(9), 100, Meaning::of(Intent::Ask, Topic::Water), Manner::plain(60)));
//! for (u, at) in talk.now(110) {
//!     assert_eq!((u.who, u.what.intent, u.what.about), (7, Intent::Ask, Topic::Water));
//!     assert!(at.through > 0 && at.through < 1_000); // ‰ of it said so far
//! }
//! ```
//!
//! Whole numbers only, and nothing here is chosen by chance or by the clock: the same
//! thing said in the same tick has the same rhythm on every machine. Nothing in the
//! world may act on it: a mind hears what the mind world says it hears.

/// One tick, ms.
pub const TICK_MS: u32 = 50;

/// What saying it is meant to do. What a sentence's tune goes by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Intent {
    /// Wants to know.
    Ask,
    /// Lets someone know.
    Tell,
    /// "You know it."
    Remind,
    Thank,
    /// Takes back something said before.
    Correct,
    /// Cries out to whoever hears.
    CallForHelp,
    Propose,
    Agree,
    Refuse,
    /// Something went well.
    Rejoice,
    /// Means well by whoever hears, and ill comes.
    Warn,
    /// Thinks well of what it is about.
    Praise,
    /// Holds something against whoever it is said to. (No mind here says this yet.)
    Accuse,
    /// Means to make someone back off.
    Threaten,
    /// Gives a thing its name, for someone to learn.
    Name,
    /// A sign agreed on, not spoken: a whistle.
    Signal,
}

pub const INTENTS: [Intent; 16] = { use Intent::*; [Ask, Tell, Remind, Thank, Correct, CallForHelp, Propose, Agree, Refuse, Rejoice, Warn, Praise, Accuse, Threaten, Name, Signal] };

/// What it is about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Topic {
    /// Nothing but what the [`Intent`] says by itself.
    #[default]
    Nothing,
    Water,
    /// Water that is there no more.
    DryWater,
    Food,
    NutTree,
    Herd,
    /// A plan to go after deer together, or after a person.
    HuntDeer,
    HuntPerson(u64),
    Person(u64),
    /// A thing by the number the mind world knows it by.
    Thing(u64),
}

/// A landmark that a place is said to be near: which (its number in the mind world), and
/// where from it the place lies, by compass point (0 to 7) and band of distance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Near { pub landmark: u64, pub towards: u8, pub band: u8 }

/// What is meant.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Meaning {
    pub intent: Intent,
    pub about: Topic,
    /// Where, as the speaker describes it.
    pub near: Vec<Near>,
    /// Whether the speaker has it only from someone else.
    pub hearsay: bool,
}

impl Default for Intent { fn default() -> Intent { Intent::Tell } }

impl Meaning {
    pub fn of(intent: Intent, about: Topic) -> Meaning { Meaning { intent, about, ..Meaning::default() } }

    /// What it comes to in plain English, for a log or a test. (Nobody in the valley says
    /// these words, and nothing sounds them.)
    pub fn plain(&self) -> String {
        use Topic::*;
        let it = match self.about { Nothing => String::new(), Water => "water".into(), DryWater => "that water is dry now".into(), Food => "food".into(), NutTree => "nut trees".into(), Herd => "where the herd keeps".into(), HuntDeer => "going after the deer".into(), HuntPerson(p) => format!("going after person {p}"), Person(p) => format!("person {p}"), Thing(t) => format!("thing {t}") };
        let does = match self.intent {
            Intent::Ask => "asks about", Intent::Tell => "tells of", Intent::Remind => "reminds of", Intent::Thank => "thanks", Intent::Correct => "takes it back:", Intent::CallForHelp => "calls for help", Intent::Propose => "proposes",
            Intent::Agree => "agrees to", Intent::Refuse => "refuses", Intent::Rejoice => "rejoices", Intent::Warn => "warns of", Intent::Praise => "speaks well of", Intent::Accuse => "accuses over", Intent::Threaten => "threatens", Intent::Name => "names", Intent::Signal => "gives the sign",
        };
        let whence = if self.hearsay { ", as heard from another" } else { "" };
        // ("Agrees to" nothing is just "agrees".)
        if it.is_empty() { format!("{}{whence}", does.trim_end_matches(" to").trim_end_matches(" of").trim_end_matches(" about").trim_end_matches(" over").trim_end_matches(':')) } else { format!("{does} {it}{whence}") }
    }

    /// How many beats it takes to say: more the more there is in it. [guess: as many as the
    /// plain sentences mind-lab gives for each have syllables, and two for each landmark]
    pub fn beats(&self) -> u32 {
        use Intent::*;
        let own = match self.intent { Ask => 6, Tell | Correct => 7, Remind => 3, Thank => 2, CallForHelp => 1, Propose => 7, Agree => 2, Refuse => 2, Rejoice => 2, Warn => 5, Praise => 5, Accuse => 6, Threaten => 4, Name => 2, Signal => return 0 };
        own + (2 * self.near.len() as u32).min(8)
    }
}

/// How it is said: read off the speaker's mind and body, never made up. All but the
/// loudness in ‰.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Manner {
    /// How loud it is meant, dB at 1 m: about 35 whispered, 60 talked, 82 shouted.
    pub db: i32,
    /// How out of breath, 0 to 1,000.
    pub breathless: i32,
    /// How they feel towards whom they speak to: −1,000 cold or angry, 1,000 warm.
    pub warmth: i32,
    /// Their mood: −1,000 low, 1,000 high.
    pub mood: i32,
    /// How stirred up they are: −1,000 drained, 1,000 beside themselves.
    pub stirred: i32,
}

impl Manner {
    /// Said so loud, with nothing else in it.
    pub fn plain(db: i32) -> Manner { Manner { db, ..Manner::default() } }
    /// The same with each part held to its range.
    pub fn held(self) -> Manner { let s = |v: i32| v.clamp(-1_000, 1_000); Manner { db: self.db.clamp(20, 105), breathless: self.breathless.clamp(0, 1_000), warmth: s(self.warmth), mood: s(self.mood), stirred: s(self.stirred) } }
}

/// One beat of it (a syllable of nothing in particular).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Beat {
    /// From when, and for how long, ms since it began.
    pub at: u32,
    pub long: u32,
    /// How much weight it carries, ‰: the one the whole thing turns on has 1,600.
    pub weight: u32,
    /// It is a breath snatched in between, and not a beat.
    pub gasp: bool,
}

/// One thing said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Utterance {
    /// Whose body, and whose it is meant for (none: whoever hears).
    pub who: u64,
    pub to: Option<u64>,
    /// The tick it began.
    pub began: u64,
    pub what: Meaning,
    pub how: Manner,
}

/// The number a thing said has its small irregularities from: always the same for it.
fn dice(u: &Utterance, k: u64) -> u32 {
    let mut z = u.who ^ u.began.rotate_left(24) ^ (u.what.intent as u64) << 56 ^ k.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    for m in [0xbf58_476d_1ce4_e5b9u64, 0x94d0_49bb_1331_11eb] { z = (z ^ z >> 30).wrapping_mul(m) }
    ((z ^ z >> 31) % 1_000) as u32
}

impl Utterance {
    pub fn new(who: u64, to: Option<u64>, began: u64, what: Meaning, how: Manner) -> Utterance { Utterance { who, to, began, what, how: how.held() } }

    /// How much of a shout it is, ‰, from plain talk's 60 dB to 82 (ANSI S3.5).
    pub fn shout(&self) -> i32 { ((self.how.db - 60) * 1_000 / 22).clamp(0, 1_000) }

    /// Its rhythm. Stirred up is quicker, a shout draws every beat out, the last beat
    /// is longest, and who is out of breath stops for air.
    pub fn beats(&self) -> Vec<Beat> {
        let (n, h, shout) = (self.what.beats(), self.how, self.shout());
        if n == 0 { return Vec::new() }
        let call = self.what.intent == Intent::CallForHelp;
        // The beat it turns on: early in blame, a warning or a no; late in a question.
        use Intent::*;
        let main = match self.what.intent { Ask => 700, Tell | Remind | Correct | Propose => 600, Accuse | Threaten => 350, Thank | Name => 200, Refuse | Warn => 150, Agree => 900, Praise | Rejoice => 400, CallForHelp => 600, Signal => 0 };
        let main = ((n - 1) * main + 500) / 1_000;
        // Speed, ‰.
        let fast = (1_000 + (120 * h.stirred + 80 * h.mood - 50 * h.warmth - 180 * shout) / 1_000).clamp(600, 1_500) as u32;
        // Air for so many beats at a time.
        let gulp = if h.breathless > 300 { (7 - 3 * h.breathless / 1_000) as u32 } else { u32::MAX };
        let (mut out, mut at) = (Vec::with_capacity(n as usize), 0);
        for i in 0..n {
            if i > 0 && i % gulp == 0 {
                let long = 260 + 120 * h.breathless as u32 / 1_000;
                out.push(Beat { at, long, weight: 0, gasp: true });
                at += long;
            }
            let weight = if i == main { 1_600 } else if i % 2 == main % 2 { 600 + dice(self, 2 * i as u64) * 2 / 5 } else { 0 };
            let mut long = 165 + 65 * weight / 1_000 + 110 * shout as u32 / 1_000;
            if i == main && shout > 500 { long = long * 5 / 4 + if call { 400 } else { 0 } }
            if i == n - 1 && !call { long = long * 3 / 2 }
            // (No two are quite as long: an eighth either way.)
            let long = long * (880 + dice(self, 2 * i as u64 + 1) * 24 / 100) / fast;
            out.push(Beat { at, long, weight, gasp: false });
            at += long;
        }
        out
    }

    /// How long it takes, ms and ticks.
    pub fn long_ms(&self) -> u32 { self.beats().last().map_or(0, |b| b.at + b.long) }
    pub fn ticks(&self) -> u32 { self.long_ms().div_ceil(TICK_MS) }
}

/// How far someone has got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// ‰ of it said, and which of its [`Utterance::beats`] they are at.
    pub through: u32,
    pub beat: usize,
}

/// One thing said and what became of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub what: Utterance,
    /// The tick it ends in, or was broken off in.
    pub ends: u64,
    pub broken_off: bool,
}

/// What is being said, and what was lately.
#[derive(Clone, Debug, Default)]
pub struct Talk { said: Vec<Said> }

/// How much of what was said is kept (more, while more than that are speaking).
pub const KEPT: usize = 64;

impl Talk {
    /// Someone begins to say this. Whatever they were at is broken off.
    pub fn say(&mut self, u: Utterance) {
        self.stop(u.who, u.began);
        // (The oldest that is over goes: nobody who still speaks is forgotten.)
        if self.said.len() >= KEPT { if let Some(k) = self.said.iter().position(|s| s.ends <= u.began) { self.said.remove(k); } }
        let ends = u.began + u.ticks().max(1) as u64;
        self.said.push(Said { what: u, ends, broken_off: false });
    }
    /// Someone falls silent in this tick (they died, or were struck dumb).
    pub fn stop(&mut self, who: u64, tick: u64) { for s in self.said.iter_mut() { if s.what.who == who && s.ends > tick { s.ends = tick; s.broken_off = true } } }
    /// Who is saying what in this tick, and how far they have got: longest at it first.
    pub fn now(&self, tick: u64) -> impl Iterator<Item = (&Utterance, Progress)> {
        self.said.iter().filter(move |s| s.what.began <= tick && tick < s.ends).map(move |s| {
            let (ms, beats) = ((tick - s.what.began) as u32 * TICK_MS, s.what.beats());
            let long = beats.last().map_or(1, |b| b.at + b.long).max(1);
            (&s.what, Progress { through: (ms * 1_000 / long).min(1_000), beat: beats.iter().rposition(|b| b.at <= ms).unwrap_or(0) })
        })
    }
    /// All that is kept, oldest first (a log).
    pub fn lately(&self) -> &[Said] { &self.said }
}

/// How hard a body breathes, by what it burns: how much air it needs now, and at rest, ml a
/// second. Kept here, and not with the sounds, so that someone who has run is as
/// breathless in what is shown as in what is heard.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Panting { pub needs: f64, pub rest: f64 }

/// Air breathed for each volume of oxygen used (25 to 30 in a person, from
/// memory), and the energy a ml of oxygen gives, J.
const AIR_FOR_OXYGEN: f64 = 26.0;
const J_PER_ML: f64 = 20.1;
/// How slowly breathing follows what the body burns, s: after a run the debt is
/// breathed off over a minute or so (time constants of 30 to 60 s, from memory).
const FOLLOWS_S: f64 = 40.0;

impl Panting {
    /// The air, ml a second, that `joules` burnt in a tick take.
    fn air(joules: f64) -> f64 { joules / (TICK_MS as f64 / 1e3) / J_PER_ML * AIR_FOR_OXYGEN }
    /// A tick in which it burnt so many joules; at rest it burns `basal`.
    pub fn tick(&mut self, burnt: f64, basal: f64) {
        if self.rest <= 0.0 { self.rest = Panting::air(basal).max(0.01); self.needs = self.rest }
        if burnt > 0.0 { self.needs += (Panting::air(burnt).max(0.5 * self.rest) - self.needs) * (TICK_MS as f64 / 1e3) / FOLLOWS_S }
    }
    /// How out of breath that is, ‰: from not at all at three times the air it needs
    /// at rest (a walk) to wholly at ten (a hard run) [guess].
    pub fn breathless(&self) -> i32 { if self.rest > 0.0 { ((self.needs / self.rest - 3.0) / 7.0 * 1_000.0).clamp(0.0, 1_000.0) as i32 } else { 0 } }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn u(intent: Intent, how: Manner) -> Utterance { Utterance::new(3, None, 10, Meaning::of(intent, Topic::Nothing), how) }

    #[test]
    fn beats_follow_each_other_and_have_one_main() {
        for i in INTENTS {
            for db in [40, 60, 90] {
                let b = u(i, Manner { db, breathless: 900, ..Manner::default() }).beats();
                assert_eq!(b.is_empty(), i == Intent::Signal);
                for w in b.windows(2) { assert_eq!(w[0].at + w[0].long, w[1].at) }
                if !b.is_empty() { assert_eq!(b.iter().filter(|b| b.weight == 1_600).count(), 1, "{i:?}") }
            }
        }
    }

    #[test]
    fn manner_shows_in_the_rhythm() {
        let long = |how| u(Intent::Tell, how).long_ms();
        let plain = long(Manner::plain(60));
        assert!((1_000..2_200).contains(&plain), "{plain} ms for seven beats");
        assert!(long(Manner { stirred: 1_000, ..Manner::plain(60) }) < plain);
        assert!(long(Manner::plain(90)) > plain);
        let gasps = |how: Manner| u(Intent::Tell, how).beats().iter().filter(|b| b.gasp).count();
        assert_eq!((gasps(Manner::plain(60)), gasps(Manner { breathless: 1_000, ..Manner::plain(60) })), (0, 1));
    }

    #[test]
    fn talk_says_who_is_at_what_and_forgets_the_oldest() {
        let mut t = Talk::default();
        t.say(u(Intent::Tell, Manner::plain(60)));
        let ends = t.lately()[0].ends;
        assert_eq!((t.now(9).count(), t.now(10).count(), t.now(ends - 1).count(), t.now(ends).count()), (0, 1, 1, 0));
        // The same one says something else half-way: the first is broken off.
        t.say(Utterance { began: 15, ..u(Intent::Refuse, Manner::plain(60)) });
        assert_eq!(t.now(15).map(|(u, _)| u.what.intent).collect::<Vec<_>>(), [Intent::Refuse]);
        assert!(t.lately()[0].broken_off && t.lately()[0].ends == 15 && !t.lately()[1].broken_off);
        // A hundred at once are all kept; once they are through, the oldest go.
        for k in 0..100 { t.say(Utterance { who: 100 + k, began: 20, ..u(Intent::Tell, Manner::plain(60)) }) }
        assert_eq!(t.now(21).filter(|(u, _)| u.who >= 100).count(), 100);
        for k in 0..200 { t.say(Utterance { who: 1, began: 1_000 * (k + 1), ..u(Intent::Tell, Manner::plain(60)) }) }
        assert!(t.lately().len() <= 103 && t.lately().last().unwrap().what.began == 200_000);
    }

    #[test]
    fn plain_english_reads() {
        assert_eq!(Meaning::of(Intent::Ask, Topic::Food).plain(), "asks about food");
        assert_eq!(Meaning::of(Intent::Agree, Topic::Nothing).plain(), "agrees");
        assert_eq!(Meaning::of(Intent::Correct, Topic::DryWater).plain(), "takes it back: that water is dry now");
    }
}
