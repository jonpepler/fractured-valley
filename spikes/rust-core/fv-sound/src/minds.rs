//! What minds chose to say, as [`fv_speech::Utterance`]s.
//!
//! mind-lab's people live in a flat map of their own. Their world keeps a list of
//! what was said each tick ([`fv_mind_lab::wild::world::Sound`]): who, to whom, how
//! loud at the mouth, and what. This only reads it, and the speaker's own mind for how
//! they feel. Whoever gives those people bodies says which body is whose, and
//! hands each [`Utterance`] to whatever shows it: the sound
//! ([`crate::creatures::Creatures::say`]), and [`fv_speech::Talk`] for the rest.

use fv_mind_lab::people::talk::{Content, Plan, Ref, Say, Target};
use fv_mind_lab::wild::bridge::Villager;
use fv_mind_lab::wild::{conflict, sim::Sim as Minds, world::World};
use fv_speech::{Intent, Manner, Meaning, Near, Topic, Utterance};

/// One thing somebody said in the mind world's last tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    /// Who (as a place in that world's `bodies`), and to whom (a face, 0: anyone).
    pub by: usize,
    pub to: u32,
    /// How loud it was meant, dB at 1 m.
    pub db: i32,
    /// What was meant; none: a threat, which mind-lab makes with no words.
    pub what: Option<Say>,
}

/// What was said in the tick `w` has just stepped, in its own order.
pub fn said(w: &World) -> Vec<Said> { w.sounds.iter().filter_map(|s| Some(Said { by: (s.by as usize).checked_sub(1)?, to: s.to, db: s.db10 / 10, what: s.words.clone() })).collect() }

fn near(refs: &[Ref]) -> Vec<Near> { refs.iter().map(|r| Near { landmark: r.landmark as u64, towards: r.dir, band: r.band }).collect() }
fn nears(refs: &[(u64, u8, u8)]) -> Vec<Near> { refs.iter().map(|r| Near { landmark: r.0, towards: r.1, band: r.2 }).collect() }

/// What a mind's own way of putting it comes to. `body`: which body a person of
/// the mind world has, by their place in it.
pub fn meaning(s: &Say, body: impl Fn(usize) -> Option<u64>) -> Meaning {
    use Say::*;
    let water = |intent, c: &Content| Meaning { intent, about: if c.dry { Topic::DryWater } else { Topic::Water }, near: near(&c.refs), hearsay: c.via.is_some() };
    let person = |p: usize| body(p).map_or(Topic::Nothing, Topic::Person);
    let hunt = |intent, p: &Plan| Meaning { intent, about: match p.target { Target::Deer => Topic::HuntDeer, Target::Person(j) => body(j as usize).map_or(Topic::Nothing, Topic::HuntPerson) }, near: near(&p.at), hearsay: p.via.is_some() };
    match s {
        AskWater => Meaning::of(Intent::Ask, Topic::Water),
        Tell(c) => water(Intent::Tell, c),
        Remind(c) => water(Intent::Remind, c),
        Correct(c) => water(Intent::Correct, c),
        Thanks => Meaning::of(Intent::Thank, Topic::Nothing),
        AskOther(w) => Meaning::of(Intent::Ask, Topic::Thing(*w as u64)),
        TellOther(w, c) => Meaning { about: Topic::Thing(*w as u64), ..water(Intent::Tell, c) },
        Help => Meaning::of(Intent::CallForHelp, Topic::Nothing),
        Propose(p) => hunt(Intent::Propose, p),
        Agree(_) => Meaning::of(Intent::Agree, Topic::Nothing),
        Decline(_) => Meaning::of(Intent::Refuse, Topic::Nothing),
        Signal => Meaning::of(Intent::Signal, Topic::Nothing),
        Caught => Meaning::of(Intent::Rejoice, Topic::Nothing),
        Warn(p) => hunt(Intent::Warn, p),
        Gossip { about, good } => Meaning::of(if *good { Intent::Praise } else { Intent::Warn }, person(*about as usize)),
        AskFood => Meaning::of(Intent::Ask, Topic::Food),
        TellFood(t) => Meaning { intent: Intent::Tell, about: Topic::Food, near: nears(&t.refs), hearsay: t.via },
        AskPlace(what) => Meaning::of(Intent::Ask, place(*what)),
        TellPlace(t) => Meaning { intent: Intent::Tell, about: place(t.what), near: nears(&t.refs), hearsay: false },
        Name(_, thing, ..) => Meaning::of(Intent::Name, Topic::Thing(*thing)),
    }
}
/// `PlaceTell::what`'s own numbers.
fn place(what: u8) -> Topic { match what { 1 => Topic::NutTree, 2 => Topic::Herd, _ => Topic::Food } }

/// How this mind says something to person `to` (none: to anyone): its own numbers for its
/// mood, how stirred or worn out it is, and what it feels for them, the grudge it
/// bears them taken off. (What its body adds, being out of breath, isn't the mind's to know.)
pub fn manner(v: &Villager, to: Option<usize>, db: i32) -> Manner {
    let m = &v.p.m.mods;
    let known = to.filter(|&j| v.p.pnode.get(j).is_some_and(|&n| n != u32::MAX));
    let warmth = known.map_or(0, |j| v.p.warmth(j) - conflict::grudge(v, j));
    // (Worn out takes off half as much as being stirred up adds [guess].)
    Manner { db, breathless: 0, warmth, mood: m.mood, stirred: m.arousal.max(m.stress) - m.fatigue / 2 }.held()
}

/// What was said in the last tick of `m`, each by the body that `body` gives its
/// speaker (whoever has none is left out), as begun in this world's `tick`. `breathless`: how
/// out of breath a body is, ‰ ([`crate::creatures::Creatures::breathless`]).
pub fn utterances(m: &Minds, tick: u64, body: impl Fn(usize) -> Option<u64>, breathless: impl Fn(u64) -> i32) -> Vec<Utterance> {
    said(&m.w).iter().filter_map(|s| utterance(m, s, tick, &body, &breathless)).collect()
}
/// One of them.
pub fn utterance(m: &Minds, s: &Said, tick: u64, body: impl Fn(usize) -> Option<u64>, breathless: impl Fn(u64) -> i32) -> Option<Utterance> {
    let who = body(s.by)?;
    let to = m.w.bodies.iter().position(|b| s.to != 0 && b.face == s.to);
    let what = s.what.as_ref().map_or(Meaning::of(Intent::Threaten, Topic::Nothing), |s| meaning(s, &body));
    let how = m.folk.get(s.by).map_or(Manner::plain(s.db), |v| manner(v, to, s.db));
    let mut how = Manner { breathless: breathless(who), ..how };
    // (A threat is cold, whatever they feel for each other otherwise.)
    if what.intent == Intent::Threaten { how.warmth = how.warmth.min(-500) }
    Some(Utterance::new(who, to.and_then(&body), tick, what, how))
}
