//! The foundational set, written in the language (text, parsed at start-up), plus the schedule
//! alternatives and the habit-maker itself. Every one of these is hand-written; the habit-maker's
//! output is not.
//!
//! Conventions a mind's habit layer (`belt`) fills in: `day` and `tod` (12 buckets a day) come
//! from the tick; `who` is an entity the mind tracks; `place` is the mind's own place index.

use super::lang::{parse, Desc};

/// Where is X at this time of day: the 3 places most seen per (who, time of day). Fades by 1/8 a night.
pub const TIMETABLE: &str = r#"
(habit "timetable"
  (slot when (key entity tod) (votes 3) place 512)
  (observe (if (= kind seen) (put when (who tod) place 1)))
  (ask (top when (who tod) 3))
  (forget (fade when 3)))"#;

/// Last seen, and if that was long ago, the places X is most often at (a habit counter).
pub const LAST_AND_HABIT: &str = r#"
(habit "last-and-habit"
  (slot last (key entity) last place 256)
  (slot habit (key entity) (votes 4) place 256)
  (observe (if (= kind seen) (put last (who) place 1) (put habit (who) place 1)))
  (ask (if (< (- tick (get last (who) at)) 30) (top last (who) 1) (top habit (who) 3)))
  (forget (fade habit 3)))"#;

/// A sequence: where X goes after each place, and how long X stays; asked, start where X was
/// last seen and step forward one place per average stay since X arrived there.
pub const SEQUENCE: &str = r#"
(habit "sequence"
  (slot last (key entity) last place 256)
  (slot arrived (key entity) last tick 256)
  (slot next (key entity place) (votes 3) place 512)
  (slot stay (key entity) count int 256)
  (observe
    (if (and (= kind seen) (!= place (get last (who) top0)))
      (put next (who (get last (who) top0)) place 1)
      (put stay (who) 0 (- tick (get arrived (who) top0)))
      (put arrived (who) tick 1))
    (if (= kind seen) (put last (who) place 1)))
  (ask (chain next (who it) (get last (who) top0)
    (/ (- tick (get arrived (who) top0)) (max 1 (/ (get stay (who) count) (max 1 (get stay (who) w0)))))))
  (forget (fade next 3)))"#;

/// The timetable with context and back-off: (who, time of day, where last seen), else (who, time of
/// day), else (who).
pub const CONTEXT_TIMETABLE: &str = r#"
(habit "context-timetable"
  (slot last (key entity) last place 256)
  (slot ctx (key entity tod place) (votes 2) place 1024)
  (slot when (key entity tod) (votes 3) place 512)
  (slot any (key entity) (votes 3) place 256)
  (observe (if (= kind seen)
    (put ctx (who tod (get last (who) top0)) place 1)
    (put when (who tod) place 1)
    (put any (who) place 1)
    (put last (who) place 1)))
  (ask (first
    (top ctx (who tod (get last (who) top0)) 3)
    (top when (who tod) 3)
    (top any (who) 3)))
  (forget (fade ctx 3) (fade when 3) (fade any 3)))"#;

/// A timetable that forgets fast (half a night): keeps up with a routine that changes.
pub const FICKLE_TIMETABLE: &str = r#"
(habit "fickle-timetable"
  (slot when (key entity tod) (votes 3) place 512)
  (observe (if (= kind seen) (put when (who tod) place 2)))
  (ask (top when (who tod) 3))
  (forget (fade when 1)))"#;

/// A blend: the timetable's vote and the last sighting's, the last weighted by how recent it is.
pub const BLEND: &str = r#"
(habit "blend"
  (slot last (key entity) last place 256)
  (slot when (key entity tod) (votes 3) place 512)
  (observe (if (= kind seen) (put when (who tod) place 1) (put last (who) place 1)))
  (ask (if (< (- tick (get last (who) at)) 15)
     (blend (700 (top last (who) 1)) (300 (top when (who tod) 3)))
     (blend (200 (top last (who) 1)) (800 (top when (who tod) 3)))))
  (forget (fade when 3)))"#;

/// The schedule alternatives, for comparison.
pub const SCHEDULES: [&str; 6] = [TIMETABLE, LAST_AND_HABIT, SEQUENCE, CONTEXT_TIMETABLE, FICKLE_TIMETABLE, BLEND];

/// Route memory: on the way to a goal, which place I went to next from here (a blocked step is dropped).
pub const ROUTES: &str = r#"
(habit "routes"
  (slot next (key place place) (votes 2) place 512)
  (observe
    (if (and (= kind moved) (or (= val none) (<= 0 val))) (put next (goal place) next 1))
    (if (and (= kind moved) (< val 0)) (drop next (goal place) next)))
  (ask (top next (goal place) 2))
  (forget (fade next 4)))"#;

/// Route memory followed to the end: from here towards a goal, up to 16 hops, where I end up
/// (it says whether my remembered route reaches the goal).
pub const ROUTE_END: &str = r#"
(habit "route-end"
  (slot next (key place place) (votes 2) place 512)
  (observe (if (= kind moved) (put next (goal place) next 1)))
  (ask (chain next (goal it) place 16)))"#;

/// What worked here: per place, the actions with the best summed outcome (signed weights).
pub const WHAT_WORKED: &str = r#"
(habit "what-worked"
  (slot worked (key place) (votes 4) act 256)
  (observe (if (= kind did) (put worked (place) act val)))
  (ask (top worked (place) 3))
  (forget (fade worked 4)))"#;

/// Who knows what (9.7): asked with `who`, does who know `what`; without, who knows `what`.
pub const WHO_KNOWS: &str = r#"
(habit "who-knows"
  (slot knows (key entity node) last int 1024)
  (slot knowers (key node) (votes 4) entity 256)
  (observe (if (= kind told)
    (put knows (to what) 1 1) (put knows (who what) 1 1)
    (put knowers (what) to 1) (put knowers (what) who 1)))
  (ask (if (!= who none) (val (get knows (who what) has)) (top knowers (what) 4))))"#;

/// Volatility: a fading total of surprise per thing.
pub const VOLATILITY: &str = r#"
(habit "volatility"
  (slot surprise (key node) count int 512)
  (observe (if (= kind surprise) (put surprise (what) 0 val)))
  (ask (val (get surprise (what) count)))
  (forget (fade surprise 2)))"#;

/// When is X around: a histogram of the (two-bucket) times of day X is seen.
pub const RHYTHM: &str = r#"
(habit "rhythm"
  (slot around (key entity) (hist 6) tod 256)
  (observe (if (= kind seen) (put around (who) (/ tod 2) 1)))
  (ask (top around (who) 2))
  (forget (fade around 4)))"#;

/// Who I meet at a place.
pub const WHO_IS_THERE: &str = r#"
(habit "who-is-there"
  (slot meet (key place) (votes 4) entity 256)
  (observe (if (= kind seen) (put meet (place) who 1)))
  (ask (top meet (place) 4))
  (forget (fade meet 3)))"#;

/// Trouble spots: surprise on an 8-cell grid.
pub const TROUBLE_SPOTS: &str = r#"
(habit "trouble-spots"
  (slot grid (key coord coord) count int 256)
  (observe (if (= kind surprise) (put grid ((/ x 8) (/ y 8)) 0 val)))
  (ask (val (get grid ((/ x 8) (/ y 8)) count)))
  (forget (fade grid 2)))"#;

/// A favour ledger: what others did for me (val > 0) or against me, per person.
pub const LEDGER: &str = r#"
(habit "ledger"
  (slot owed (key entity) count int 128)
  (observe (if (and (= kind did) (!= who none)) (put owed (who) 0 val)))
  (ask (val (get owed (who) count)))
  (forget (fade owed 5)))"#;

/// Composition (round-2 revision): how do I get to where X is now? Asks the timetable where X
/// is at this time of day, then the route memory for the next step there. Both sub-habits' costs
/// come out of this one call's fuel, and its static bound includes theirs.
pub const GO_FIND: &str = r#"
(habit "go-find"
  (uses timetable routes)
  (ask (sub routes "" ((place place) (goal (sub timetable "" ((who who) (tod tod)) 0))))))"#;

/// Play (see the note's catalogue): small habits written to see how easy the language is.
/// When does trouble happen: surprise per time of day.
pub const DANGER_CLOCK: &str = r#"
(habit "danger-clock"
  (slot when (key tod) count int 12)
  (observe (if (= kind surprise) (put when (tod) 0 val)))
  (ask (val (get when (tod) count)))
  (forget (fade when 2)))"#;

/// Who is usually at a place at this time of day (the timetable turned round).
pub const WHO_WILL_BE_THERE: &str = r#"
(habit "who-will-be-there"
  (slot there (key place tod) (votes 4) entity 512)
  (observe (if (= kind seen) (put there (place tod) who 1)))
  (ask (top there (place tod) 4))
  (forget (fade there 3)))"#;

/// Composition: would telling `to` about `what` be news? Asks who-knows.
pub const IS_IT_NEWS: &str = r#"
(habit "is-it-news"
  (uses who-knows)
  (ask (val (if (= (sub who-knows "" ((who to) (what what)) 0) 1) 0 1))))"#;

/// Composition on a made map: the places next to my goal (where to wait, or to look around),
/// through the map's "near" view. Works with whatever map this mind made, or none.
pub const NEAR_GOAL: &str = r#"
(habit "near-goal"
  (uses map)
  (ask (sub map "near" ((place goal)))))"#;

pub const PLAY: [&str; 4] = [DANGER_CLOCK, WHO_WILL_BE_THERE, IS_IT_NEWS, NEAR_GOAL];

pub const FOUNDATION: [&str; 11] = [TIMETABLE, ROUTES, ROUTE_END, WHAT_WORKED, WHO_KNOWS, VOLATILITY, RHYTHM, WHO_IS_THERE, TROUBLE_SPOTS, LEDGER, LAST_AND_HABIT];

/// The habit-maker, itself a habit. Its questions slot counts the cost of what was thought
/// through, per question (the field wanted, the kind of record that answers it, the fields
/// given, the subject); its log keeps the last 4096 things seen, done and walked; its library
/// the shapes that won. The grammar is the default maker's character. (Its name, "tool-maker",
/// is kept from before the rename to habits: names are part of a description's digest, and the
/// rename changes no hash.)
pub const MAKER: &str = r#"
(habit "tool-maker"
  (slot questions (key field kind int entity) count int 64)
  (slot log (key) (ring 4096) int 1)
  (slot lib (key) (votes 4) int 1)
  (observe
    (if (= kind asked) (put questions (want from given who) 0 cost))
    (if (!= kind asked) (push log)))
  (ask (make questions log lib
    (grammar (feats who tod (/ tod 4) (% day 2) (% day 3) prev (since 25) place goal)
      (cells (votes 3) last) (keys 3) backoff paths (cap 512) (per-kb 20) (per-fuel 2) (budget 30000000) (gap 15) (fast 64) (min 20))))
  (forget (fade questions 1)))"#;

/// A frugal maker: few features, short keys, a small budget, storage costs it more.
pub const FRUGAL_MAKER: &str = r#"
(habit "frugal-maker"
  (slot questions (key field kind int entity) count int 16)
  (slot log (key) (ring 1024) int 1)
  (slot lib (key) (votes 4) int 1)
  (observe
    (if (= kind asked) (put questions (want from given who) 0 cost))
    (if (!= kind asked) (push log)))
  (ask (make questions log lib
    (grammar (feats who (/ tod 4) prev place goal) (cells last (votes 2)) (keys 2) (cap 128) (per-kb 200) (per-fuel 10) (budget 3000000) (gap 30) (fast 64) (min 10))))
  (forget (fade questions 1)))"#;

pub fn load(src: &str) -> Desc { parse(src).unwrap_or_else(|e| panic!("{e}\n{src}")) }

// ------------------------------------------------------------------ habits S1: big nodes

/// Habits S1 (decision 12.1): hungry, at a place → the place nearby where I last ate. Hand-written.
pub const FED_NEARBY: &str = r#"
(habit "fed-nearby"
  (when all hunger here)
  (slot ate (key place) last tick 64)
  (observe (if (and (= kind did) (= act eat)) (put ate (place) tick 1)))
  (ask (near ate place 20 1))
  (push 1000)
  (expect did eat 120))"#;

/// Habits S1: someone on my mind and out of sight → where I last saw them if that was lately,
/// else where they usually are. Hand-written.
pub const WHERE_IS: &str = r#"
(habit "where-is"
  (when all someone)
  (slot last (key entity) last place 64)
  (slot usual (key entity) (votes 3) place 64)
  (observe (if (= kind seen) (put last (who) place 1) (put usual (who) place 10)))
  (ask (if (< (- tick (get last (who) at)) 60) (top last (who) 1) (top usual (who) 3)))
  (push 800)
  (expect seen 60)
  (forget (fade usual 3)))"#;

/// Habits S1: evening or tiredness → where I most often sleep. Hand-written.
pub const HOME_AT_DUSK: &str = r#"
(habit "home-at-dusk"
  (when any evening fatigue)
  (slot slept (key) (votes 2) place 1)
  (observe (if (and (= kind did) (= act sleep)) (put slept () place 100)))
  (ask (top slept () 1))
  (push 800)
  (expect did sleep 120)
  (forget (fade slept 4)))"#;

/// Habits S1: where I drank, and when (a helper: other habits ask it; it never fires itself).
pub const DRINK_SPOTS: &str = r#"
(habit "drink-spots"
  (slot drank (key place) last tick 64)
  (observe (if (and (= kind did) (= act drink)) (put drank (place) tick 1)))
  (ask (near drank place 60 1)))"#;

/// Habits S1: thirsty, at a place, and far from where I last drank → the next place on the way I
/// walked there before (else that water itself). Asks `drink-spots`. Hand-written.
pub const WAY_TO_WATER: &str = r#"
(habit "way-to-water"
  (when all thirst here)
  (uses drink-spots)
  (slot next (key place place) (votes 2) place 256)
  (observe (if (= kind moved) (put next (goal place) next 1)))
  (ask (if (< 8 (dist place (sub drink-spots "" ((place place)) 0)))
    (first
      (top next ((sub drink-spots "" ((place place)) 0) place) 1)
      (sub drink-spots "" ((place place))))
    (val none)))
  (view goal (sub drink-spots "" ((place place))))
  (push 1000)
  (expect did drink 150 at goal)
  (forget (fade next 4)))"#;

/// S1's habits, in the order a mind holds them (a helper before the habits that ask it).
pub const S1: [&str; 5] = [FED_NEARBY, WHERE_IS, HOME_AT_DUSK, DRINK_SPOTS, WAY_TO_WATER];

// ------------------------------------------------- habits S3 (12.9): S1's habits in felt units
//
// The same five habits, regenerated in felt units: no cells or ticks. At a pace of one cell a
// tick and 4 felt minutes a tick (`lang::felt`), each converts to exactly the number it replaces
// (20 cells = 80 minutes' walk; 8 cells = 32; 60 ticks = 240 minutes; 120 ticks = 480; 150 = 600),
// so a mind with the felt form does what one with the old form does.

pub const FED_NEARBY_F: &str = r#"
(habit "fed-nearby"
  (when all hunger here)
  (slot ate (key place) last tick 64)
  (observe (if (and (= kind did) (= act eat)) (put ate (place) tick 1)))
  (ask (near ate place (walk 80) 1))
  (push 1000)
  (expect did eat (minutes 480)))"#;

pub const WHERE_IS_F: &str = r#"
(habit "where-is"
  (when all someone)
  (slot last (key entity) last place 64)
  (slot usual (key entity) (votes 3) place 64)
  (observe (if (= kind seen) (put last (who) place 1) (put usual (who) place 10)))
  (ask (if (< (since (get last (who) at)) 240) (top last (who) 1) (top usual (who) 3)))
  (push 800)
  (expect seen (minutes 240))
  (forget (fade usual 3)))"#;

pub const HOME_AT_DUSK_F: &str = r#"
(habit "home-at-dusk"
  (when any evening fatigue)
  (slot slept (key) (votes 2) place 1)
  (observe (if (and (= kind did) (= act sleep)) (put slept () place 100)))
  (ask (top slept () 1))
  (push 800)
  (expect did sleep (minutes 480))
  (forget (fade slept 4)))"#;

pub const DRINK_SPOTS_F: &str = r#"
(habit "drink-spots"
  (slot drank (key place) last tick 64)
  (observe (if (and (= kind did) (= act drink)) (put drank (place) tick 1)))
  (ask (near drank place (walk 240) 1)))"#;

pub const WAY_TO_WATER_F: &str = r#"
(habit "way-to-water"
  (when all thirst here)
  (uses drink-spots)
  (slot next (key place place) (votes 2) place 256)
  (observe (if (= kind moved) (put next (goal place) next 1)))
  (ask (if (< 32 (walk place (sub drink-spots "" ((place place)) 0)))
    (first
      (top next ((sub drink-spots "" ((place place)) 0) place) 1)
      (sub drink-spots "" ((place place))))
    (val none)))
  (view goal (sub drink-spots "" ((place place))))
  (push 1000)
  (expect did drink (minutes 600) at goal)
  (forget (fade next 4)))"#;

/// S1's habits in felt units (12.9), in the same order.
pub const S1F: [&str; 5] = [FED_NEARBY_F, WHERE_IS_F, HOME_AT_DUSK_F, DRINK_SPOTS_F, WAY_TO_WATER_F];
