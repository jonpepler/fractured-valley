//! What people can say or write. Content is structured, never text: English appears only in
//! logs. Words name things **in the world** (a landmark's name, a person's name), the shared
//! convention of a language; what a word *means to a mind* is that mind's own node for it, found
//! through its own lexicon. Nothing in an utterance is a node id: nodes are never shared.
//!
//! A place is described the way the speaker's own mind holds it: by the landmarks it knows near
//! it, each with a compass direction (8 points) and a distance band ("close to", "a short walk
//! from"). A drawn map instead places it among landmarks by drawn offsets (to 2 cells). The
//! listener grounds it in its own landmarks, wherever *it* believes they are. Nothing is ever
//! garbled on purpose: what drifts in a retelling falls out of each mind's own grounding.

/// A word: a landmark or a person, by its world id (the name everyone uses for it).
pub type Word = u32;

/// One spoken reference: "<band> <landmark>, towards <dir>".
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Ref { pub landmark: Word, pub dir: u8, pub band: u8 }
/// One drawn reference: the landmark drawn at this offset from the described place, in units of
/// 2 cells (the drawing's precision).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Drawn { pub landmark: Word, pub dx: i8, pub dy: i8 }

/// A claim about a place: water is there (or, `dry`, no longer), described by spoken references
/// or by a drawing, with the speaker's stated confidence, and who they had it from (`via`: "Bryn
/// said Ash said").
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Content { pub refs: Vec<Ref>, pub drawn: Vec<Drawn>, pub conf: i32, pub via: Option<usize>, pub dry: bool }

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub enum Say {
    /// "Where can I find water?"
    AskWater,
    /// A claim about a water place.
    Tell(Content),
    /// "You know it: the water by …" (the teller thinks the listener knows it already).
    Remind(Content),
    /// "Thank you (for the water)."
    Thanks,
    /// "That water by … is dry now." (an honest teller correcting itself).
    Correct(Content),
    /// "Where is the …?" about something else entirely (used to test sharing back).
    AskOther(u32),
    /// An answer to `AskOther`: "it's at …" (refs only; what it is is in the question).
    TellOther(u32, Content),
    /// Stage 3: "Help!", shouted. It carries no content: who cried and from where is in the sound.
    Help,
    /// Stage 4: a proposed plan ("you and I wait right by the rock; Bryn drives from north of the
    /// oak; when I whistle, drive").
    Propose(Plan),
    /// Stage 4: "I'm in" / "not me" to a plan (by its revision).
    Agree(u8),
    Decline(u8),
    /// Stage 4: the plan's signal (a whistle).
    Signal,
    /// Stage 4: "Got it!" (the deer is caught).
    Caught,
    /// Stage 4: passing a plan on to its target, in private ("they mean to wait for you by …").
    Warn(Plan),
    /// Stage 5: gossip, "X is good to know" or "watch out for X": a feeling about a third person,
    /// by name. What the hearer makes of it is its own (`village::life`).
    Gossip { about: u8, good: bool },
    /// The stand-in world's `forage1` (`wild::forage`): "Where is there food now?", asked of one
    /// person.
    AskFood,
    /// `forage1`: an answer to `AskFood`: a food place as the teller knows it (`FoodTell`).
    TellFood(FoodTell),
    /// The follow-ups to decision 22.11 (`wild::teach`): "Where does the herd keep?" (`what`:
    /// `PlaceTell::what`), asked of one person.
    AskPlace(u8),
    /// The follow-ups: a place told of, unasked (nut trees at the hut, a mother's food places to her
    /// child) or as an answer to `AskPlace` (a herd's ground).
    TellPlace(PlaceTell),
    /// `words2` (`wild::words`): a mother names a landmark in view to her child ("the rock"),
    /// pointing: the word, the world handle of the thing she means, the bearing she points along
    /// (4096ths of a turn) and how far she looks (felt seconds). The hearer binds the word to what it sees itself along her point; the
    /// handle is read only by a measure (wrong bindings).
    Name(u32, u64, u16, u16),
}

/// `forage1` (`wild::forage`): a food place described by the teller. `place` and each landmark are
/// names of things as the world names them (a handle's value: the listener can only compare them
/// with the things it knows, as a word is grounded in `talk`); each landmark comes with the compass
/// point and distance band (`band_dir`) from it to the place, in the teller's own map. `kj`: what
/// the teller expects there in this part of the year; `via`: the teller has it only from others.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct FoodTell { pub place: u64, pub refs: Vec<(u64, u8, u8)>, pub kj: i32, pub via: bool }

/// The follow-ups to decision 22.11 (`wild::teach`): a place described by the teller as `FoodTell`
/// describes one: what it is (`what`: 1 a nut tree, 2 a herd's ground, 3 a food place a mother
/// tells her child of), the place's name (0 for a ground, which is a spot, not a thing), the
/// landmarks near it, a number (nuts seen; for a food place, the kJ the teller got there), how many
/// days ago the teller saw it (nuts), and the season band the number is for (a food place).
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct PlaceTell { pub what: u8, pub place: u64, pub refs: Vec<(u64, u8, u8)>, pub n: i32, pub age: u16, pub band: u8 }

/// Stage 4: a role in a plan.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Role {
    /// Go to the place, wait for the signal there, then drive the quarry ahead of you.
    Drive,
    /// Go to the place and wait there, hidden; strike the quarry when it comes close.
    Wait,
}
pub const ROLE_WORDS: [&str; 2] = ["drive", "wait"];
impl Role { pub fn i(self) -> usize { self as usize } }

/// Stage 4: what a plan is after: the deer, or a person (by name).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Target { Deer, Person(u8) }

/// Stage 4: a plan as words. Places are described by landmarks, as in teaching: the quarry's
/// place (`at`), and each member's (`roles`: who, what, where). Nothing in it is a node id.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Plan { pub rev: u8, pub by: u8, pub target: Target, pub at: Vec<Ref>, pub roles: Vec<(u8, Role, Vec<Ref>)>,
    /// A plan passed on: whose it is (the one who first proposed it).
    pub via: Option<u8> }
impl Plan {
    pub fn render(&self) -> String {
        let place = |r: &Vec<Ref>| r.iter().map(|r| format!("{} landmark {} (towards {})", BAND_WORDS[r.band as usize], r.landmark, DIR_WORDS[r.dir as usize])).collect::<Vec<_>>().join(", ");
        let tgt = match self.target { Target::Deer => "the deer".to_string(), Target::Person(j) => super::world::name(j as usize).to_string() };
        let roles: Vec<String> = self.roles.iter().map(|(j, r, p)| format!("{} {} {}", super::world::name(*j as usize), ROLE_WORDS[r.i()], place(p))).collect();
        format!("{tgt} is {}; {}; drive on my whistle", place(&self.at), roles.join("; "))
    }
}

/// Distance bands: (largest distance in the band, the distance a listener takes it to mean,
/// half the band's width).
pub const BANDS: [(i32, i32, i32); 5] = [(3, 2, 2), (8, 5, 3), (15, 11, 4), (25, 20, 5), (99, 32, 8)];
pub const BAND_WORDS: [&str; 5] = ["right by", "close to", "a short walk from", "a walk from", "far from"];
/// The 8 compass points as unit vectors (per mille); y grows southward.
pub const DIRS: [(i32, i32); 8] = [(1000, 0), (707, -707), (0, -1000), (-707, -707), (-1000, 0), (-707, 707), (0, 1000), (707, 707)];
pub const DIR_WORDS: [&str; 8] = ["sunrise", "north-east", "north", "north-west", "sunset", "south-west", "south", "south-east"];

/// The band and compass point of an offset.
pub fn band_dir(dx: i32, dy: i32) -> (u8, u8) {
    let d = ((dx * dx + dy * dy) as u32).isqrt() as i32;
    let band = BANDS.iter().position(|b| d <= b.0).unwrap_or(4) as u8;
    let dir = (0..8).max_by_key(|&k| (DIRS[k].0 as i64 * dx as i64 + DIRS[k].1 as i64 * dy as i64, -(k as i64))).unwrap() as u8;
    (band, dir)
}
/// Where a spoken reference puts the place, from where the listener believes the landmark is,
/// and how far off that could be (band half-width plus half a compass sector at that distance).
pub fn from_ref(lx: i32, ly: i32, r: &Ref) -> (i32, i32, i32) {
    let (_, c, hw) = BANDS[r.band as usize];
    let (dx, dy) = DIRS[r.dir as usize];
    (lx + dx * c / 1000, ly + dy * c / 1000, hw + c * 383 / 1000)
}

impl Content {
    pub fn render(&self) -> String {
        let mut parts: Vec<String> = self.refs.iter().map(|r| format!("{} landmark {} (towards {})", BAND_WORDS[r.band as usize], r.landmark, DIR_WORDS[r.dir as usize])).collect();
        if !self.drawn.is_empty() { parts.push(format!("a drawing with {} landmarks", self.drawn.len())); }
        let via = self.via.map(|v| format!(" ({} said so)", super::world::name(v as usize))).unwrap_or_default();
        format!("{}water, {}{via}", if self.dry { "no " } else { "" }, parts.join(", "))
    }
}
impl Say {
    pub fn render(&self) -> String {
        match self {
            Say::AskWater => "Where can I find water?".into(),
            Say::Tell(c) => format!("There's {}.", c.render()),
            Say::Remind(c) => format!("You know it: {}.", c.render()),
            Say::Thanks => "Thank you!".into(),
            Say::Correct(c) => format!("Careful: {}, now.", c.render()),
            Say::AskOther(w) => format!("Where is thing {w}?"),
            Say::TellOther(w, c) => format!("Thing {w} is {}.", c.render()),
            Say::Help => "Help!".into(),
            Say::Propose(p) => format!("Here's the plan (#{}): {}.", p.rev, p.render()),
            Say::Agree(r) => format!("I'm in (#{r})."),
            Say::Decline(r) => format!("Not me (#{r})."),
            Say::Signal => "(whistles)".into(),
            Say::Caught => "Got it!".into(),
            Say::Warn(p) => format!("(whispers) They have a plan: {}.", p.render()),
            Say::Gossip { about, good } => if *good { format!("{} is good to know.", super::world::name(*about as usize)) } else { format!("Watch out for {}.", super::world::name(*about as usize)) },
            Say::AskFood => "Where is there food now?".into(),
            Say::AskPlace(_) => "Where does the herd keep?".into(),
            Say::TellPlace(t) => format!("I know a place ({}, {} landmarks, {}).", t.what, t.refs.len(), t.n),
            Say::Name(w, ..) => format!("(points) That's thing {w}."),
            Say::TellFood(t) => format!("There's food at place {} ({} landmarks; about {} kJ){}.", t.place, t.refs.len(), t.kj, if t.via { ", so I'm told" } else { "" }),
        }
    }
    /// The content of a claim, if this is one.
    pub fn content(&self) -> Option<&Content> {
        match self { Say::Tell(c) | Say::Remind(c) | Say::Correct(c) | Say::TellOther(_, c) => Some(c), _ => None }
    }
}
