//! **Contests: aggression in the mind layer** (WO23; decision 24.4: minds can be violent, but are
//! slow to it). The species-agnostic core. Design: the store's
//! `research/aggression-2026-12-22/design.md`.
//!
//! A contest is a ladder: display, then threat, then contact, then a fight, then (for a species
//! that has them) a fight with weapons. Each round, a mind
//! weighs **its own estimate** of winning against what is at stake and what the next rung would
//! cost it, and escalates one rung, holds, or yields:
//!
//! - **Fighting ability** (resource-holding potential: Parker 1974) is the mind's own reading of
//!   size, condition, allies in sight and its confidence (the winner/loser effect: Hsu, Earley &
//!   Wolf 2006; Yan et al. 2024). A rival's ability is an **estimate**: what was seen of it, what
//!   was remembered or told, and noise. Each rung the rival matches raises the estimate
//!   (sequential assessment: Enquist & Leimar 1983), so a rival that keeps up is taken for a
//!   stronger one, and closely matched rivals go further up the ladder.
//! - **The chance of winning** is `s² / (s² + o²)`: DomWorld's `s / (s + o)` (Hemelrijk 1999),
//!   sharpened, and here one mind's estimate, not the world's. A level must stand a couple of
//!   rounds before a mind goes higher (see if display settles it), unless it is hot with anger.
//! - **The felt cost of a rung** is the species' cost, raised by fear of this rival and by what the
//!   mind has learnt fighting brings (its norms), lowered by anger (reactive aggression lowers the
//!   felt cost: Berkowitz 1989; Wrangham 2018). Holding a rung also costs time each round, so a
//!   display that settles nothing ends (the war of attrition: Maynard Smith 1974).
//!
//! Most contests end at display or threat because each rung's cost rises faster than most stakes,
//! and because a rival who matches you is evidence you'd lose.
//!
//! Integer only, no state of its own and no chance of its own: the caller passes a roll from the
//! seeded hash (`rng::roll`). The same core serves people and animals with their own
//! `ContestParams`. Predation is foraging and doesn't come here.

/// A rung of the ladder.
pub const DISPLAY: u8 = 0;
pub const THREAT: u8 = 1;
pub const CONTACT: u8 = 2;
pub const FIGHT: u8 = 3;
/// A fight with weapons (clubs, spears): the last rung, as in the Yanomamö duels that climb from
/// chest-pounding to side-slapping to club fights and only then to arrows (Chagnon 1968).
pub const ARMED: u8 = 4;
pub const RUNGS: usize = 5;
/// Rung names, for reports.
pub const RUNG_NAMES: [&str; RUNGS] = ["display", "threat", "contact", "fight", "armed"];

/// What a species brings to a contest (all per mille unless stated).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct ContestParams {
    /// Which rungs the species can do (a bit per rung): a fish might lack threat by voice, a deer
    /// lacks a shove.
    pub rungs: u8,
    /// The cost each rung risks, as felt by a mind with no fear, anger or norms, on the stake's
    /// scale (a stake of 1000 is the most a mind can want).
    pub cost: [i32; RUNGS],
    /// The time cost of holding a rung for one more round.
    pub per_round: i32,
    /// How much better escalating must look than holding (hysteresis), and the spread of the
    /// noise added to the comparison (± half of it).
    pub margin: i32,
    pub noise: i32,
    /// Rounds a level must stand unsettled before a mind goes higher (display first, and see if
    /// it settles), and the anger above which a mind skips the wait (a hot temper).
    pub settle: i32,
    pub hot: i32,
    /// Sequential assessment: each round at a level is more evidence, so a mind gives up once its
    /// chance of winning falls below `500 − doubt / (1 + rounds)` (it starts unsure and becomes
    /// surer it is the weaker one). Clear mismatches end at the first level; close ones run on.
    pub doubt: i32,
    /// How much each rung a rival matches adds to the estimate of it (per mille of the estimate).
    pub persist: i32,
    /// Weight of each ally in sight in fighting ability, and the most allies counted.
    pub ally: i32,
    pub allies_max: i32,
    /// How far confidence moves after a win and a loss (towards ±1000), and how much of it is
    /// kept a day (per mille).
    pub win_gain: i32,
    pub loss_gain: i32,
    pub keep_day: i32,
    /// How much anger lowers felt cost at full anger (per mille of the cost), and how much fear of
    /// the rival and the norm raise it at full strength.
    pub anger_cut: i32,
    pub fear_rise: i32,
    pub norm_rise: i32,
}

impl ContestParams {
    /// People: they can do every rung; a fight risks most of what they could want; a shove a fifth
    /// of that. Calibrated in the WO23 runs (design note §5).
    pub const PEOPLE: ContestParams = ContestParams {
        rungs: 0b11111,
        cost: [0, 60, 220, 420, 800],
        per_round: 40,
        margin: 30,
        noise: 120,
        settle: 3,
        hot: 750,
        doubt: 400,
        persist: 30,
        ally: 150,
        allies_max: 3,
        win_gain: 200,
        loss_gain: 250,
        keep_day: 800,
        anger_cut: 550,
        fear_rise: 900,
        norm_rise: 700,
    };
    pub fn can(&self, rung: u8) -> bool { (rung as usize) < RUNGS && self.rungs & (1 << rung) != 0 }
    /// The next rung up the species can do, if any.
    pub fn next(&self, rung: u8) -> Option<u8> { ((rung + 1)..RUNGS as u8).find(|&r| self.can(r)) }
}

/// A body's fighting ability as one mind reads it (its own, or its estimate of another's).
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct Ability {
    /// Size (0 a newborn .. 1000 a full-grown adult of the species).
    pub size: i32,
    /// Condition: 1000 fit, fed and unhurt, falling with hunger, pain and wounds.
    pub condition: i32,
    /// Allies in sight who would stand with it.
    pub allies: i32,
    /// Confidence (−1000 .. 1000): the winner/loser effect, for its own ability only.
    pub confidence: i32,
}

/// Fighting ability on one scale (at least 1).
pub fn rhp(p: &ContestParams, a: &Ability) -> i32 {
    let base = a.size.clamp(0, 1000) * (300 + a.condition.clamp(0, 1000) * 7 / 10) / 1000;
    let allies = p.ally * a.allies.clamp(0, p.allies_max);
    let conf = 1000 + a.confidence.clamp(-1000, 1000) / 2;
    ((base + allies) * conf / 1000).max(1)
}

/// What one mind holds about its rival in this contest.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct Rival {
    /// The rival as seen now.
    pub seen: Ability,
    /// Past contests with this rival: wins minus losses (−8 .. 8).
    pub record: i32,
    /// Told it is dangerous ("watch out for …"), 0 .. 1000.
    pub told: i32,
    /// Rungs the rival has matched in this contest.
    pub matched: i32,
}

/// One mind's estimate of its rival's ability.
pub fn estimate(p: &ContestParams, r: &Rival) -> i32 {
    let mut o = rhp(p, &Ability { confidence: 0, ..r.seen });
    // Remembered outcomes: each loss to it a sixth more, each win over it a sixth less.
    o = o * (6 - r.record.clamp(-3, 3)) / 6;
    o = o * (1000 + r.told.clamp(0, 1000) / 3) / 1000;
    o = o * (1000 + p.persist * r.matched.clamp(0, 6)) / 1000;
    o.max(1)
}

/// What a mind feels about this contest.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct Feel {
    /// Anger now (0 .. 1000).
    pub anger: i32,
    /// Fear of this rival (0 .. 1000).
    pub fear: i32,
    /// What it has learnt fighting brings (−1000 gain .. 1000 harm: punishment, shunning).
    pub norm: i32,
}

/// The felt cost of a rung.
pub fn felt_cost(p: &ContestParams, rung: u8, f: &Feel) -> i32 {
    let c = p.cost[(rung as usize).min(RUNGS - 1)];
    let up = 1000 + f.fear.clamp(0, 1000) * p.fear_rise / 1000 + f.norm.clamp(-1000, 1000) * p.norm_rise / 1000;
    let down = 1000 - f.anger.clamp(0, 1000) * p.anger_cut / 1000;
    (c * up.max(100) / 1000 * down / 1000).max(0)
}

/// A mind's choice for the next round.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Choice { Yield, Hold, Escalate(u8) }

/// The chance of winning, as this mind sees it (per mille): `s² / (s² + o²)`.
pub fn win_chance(p: &ContestParams, own: &Ability, rival: &Rival) -> i32 {
    // Squared: a clearly stronger body nearly always wins a real fight, so a clear difference is
    // read as a near-certain outcome, and only close matches leave the outcome open.
    let s = rhp(p, own) as i64;
    let o = estimate(p, rival) as i64;
    (s * s * 1000 / (s * s + o * o)) as i32
}

/// One round: `stake` (0 .. 1000), the rung the mind is on and the rung its rival is on (`None`
/// before a first act), the rounds the contest has stood at its current level, and a roll in
/// 0..1000 from the seeded hash. The contest stands at the higher of the two rungs: a mind facing
/// a shove bears a shove's risk whatever it does itself, so it matches, goes higher, or yields.
pub fn choose(p: &ContestParams, stake: i32, rung: Option<u8>, theirs: Option<u8>, rounds: i32, own: &Ability, rival: &Rival, f: &Feel, roll: i32) -> Choice {
    let stake = stake.clamp(0, 1000);
    if stake == 0 { return Choice::Yield; }
    // Fear of this rival is also a belief about it: an afraid mind expects to lose more.
    let chance = win_chance(p, own, rival) * (1000 - f.fear.clamp(0, 1000) / 3) / 1000;
    let gain = stake * chance / 1000;
    let noise = (roll.clamp(0, 999) - 500) * p.noise / 1000;
    let level = match (rung, theirs) { (Some(a), Some(b)) => Some(a.max(b)), (a, b) => a.or(b) };
    let up = match level { None => (0..RUNGS as u8).find(|&r| p.can(r)), Some(r) => p.next(r) };
    let waited = level.is_none() || rounds >= p.settle || f.anger >= p.hot;
    if let Some(n) = up.filter(|_| waited) {
        if gain - felt_cost(p, n, f) > p.margin + noise { return Choice::Escalate(n); }
    }
    match level {
        Some(l) if gain >= felt_cost(p, l, f) + p.per_round * rounds.max(0) && chance >= 500 - p.doubt / (1 + rounds.max(0)) => if rung == Some(l) || !p.can(l) { Choice::Hold } else { Choice::Escalate(l) },
        _ => Choice::Yield,
    }
}

/// Confidence after a contest: a win moves it a share of the way to 1000, a loss to −1000.
pub fn after_contest(p: &ContestParams, confidence: i32, won: bool) -> i32 {
    let c = confidence.clamp(-1000, 1000);
    if won { c + (1000 - c) * p.win_gain / 1000 } else { c - (c + 1000) * p.loss_gain / 1000 }
}

/// Confidence a day later: it drifts back towards 0.
pub fn decay_day(p: &ContestParams, confidence: i32) -> i32 { confidence * p.keep_day / 1000 }

#[cfg(test)]
mod tests {
    use super::*;
    const P: ContestParams = ContestParams::PEOPLE;
    fn adult() -> Ability { Ability { size: 1000, condition: 1000, allies: 0, confidence: 0 } }
    fn rival(a: Ability) -> Rival { Rival { seen: a, ..Rival::default() } }

    /// Run a contest between two minds to its end: the rung reached and who yielded (0 or 1).
    fn contest(stake: [i32; 2], a: [Ability; 2], f: [Feel; 2], seed: u64) -> (u8, usize) {
        let mut rung: [Option<u8>; 2] = [None, None];
        let mut rounds = 0;
        let mut top = 0u8;
        for t in 0..80u32 {
            let level = rung[0].max(rung[1]);
            for i in 0..2 {
                let j = 1 - i;
                let mut r = rival(a[j]);
                r.matched = rung[j].map_or(0, |x| x as i32 + 1);
                let roll = crate::rng::roll(seed, t, i as u32, 0xc0);
                match choose(&P, stake[i], rung[i], rung[j], rounds, &a[i], &r, &f[i], roll) {
                    Choice::Yield => return (top, i),
                    Choice::Hold => {}
                    Choice::Escalate(n) => { rung[i] = Some(n); top = top.max(n); }
                }
            }
            if rung[0].max(rung[1]) == level { rounds += 1; } else { rounds = 0; }
        }
        (top, 2)
    }

    #[test]
    fn no_stake_never_escalates() {
        for s in 0..200 { assert_eq!(choose(&P, 0, None, None, 0, &adult(), &rival(adult()), &Feel { anger: 1000, ..Feel::default() }, (s * 5) as i32), Choice::Yield); }
    }

    #[test]
    fn most_contests_end_early_and_matched_ones_go_further() {
        let mut ends = [0u32; RUNGS];
        let mut matched_top = 0u32; let mut mism_top = 0u32;
        for seed in 0..400u64 {
            let st = 100 + (seed as i32 * 37) % 500;
            let small = Ability { size: 700, ..adult() };
            let (t, _) = contest([st, st], [adult(), adult()], [Feel::default(); 2], seed);
            ends[t as usize] += 1; matched_top += t as u32;
            let (t2, _) = contest([st, st], [adult(), small], [Feel::default(); 2], seed);
            mism_top += t2 as u32;
        }
        assert!(ends[0] + ends[1] >= 240, "{ends:?}");
        assert!(ends[3] <= 20, "{ends:?}");
        assert!(matched_top >= mism_top, "{matched_top} {mism_top}");
    }

    #[test]
    fn anger_raises_and_fear_and_norms_lower_escalation() {
        let tops = |f: Feel| (0..300u64).map(|s| contest([800, 800], [adult(), adult()], [f, Feel::default()], s).0 as u32).sum::<u32>();
        let calm = tops(Feel::default());
        // An angry mind presses on: its rival gives way more often.
        let rival_yields = |f: Feel| (0..300u64).filter(|&s| contest([500, 500], [adult(), adult()], [f, Feel::default()], s).1 == 1).count();
        assert!(rival_yields(Feel { anger: 900, ..Feel::default() }) > rival_yields(Feel::default()));
        assert!(tops(Feel { fear: 800, ..Feel::default() }) <= calm);
        assert!(tops(Feel { norm: 900, ..Feel::default() }) <= calm);
        // A mind afraid of its rival gives way more often.
        let yields = |f: Feel| (0..300u64).filter(|&s| contest([800, 800], [adult(), adult()], [Feel::default(), f], s).1 == 1).count();
        let base = yields(Feel::default());
        assert!(yields(Feel { fear: 800, ..Feel::default() }) > base, "{base}");
        // Two minds that have both learnt fighting brings harm go less far up the ladder.
        let both = |f: Feel| (0..300u64).map(|s| contest([600, 600], [adult(), adult()], [f, f], s).0 as u32).sum::<u32>();
        assert!(both(Feel { norm: 900, ..Feel::default() }) < both(Feel::default()), "{} {}", both(Feel { norm: 900, ..Feel::default() }), both(Feel::default()));
        assert!(both(Feel { norm: -600, ..Feel::default() }) >= both(Feel::default()));
    }

    #[test]
    fn the_weaker_mostly_yields() {
        let weak = Ability { size: 600, condition: 600, ..adult() };
        let yields = (0..300u64).filter(|&s| contest([600, 600], [adult(), weak], [Feel::default(); 2], s).1 == 1).count();
        assert!(yields >= 200, "{yields}");
    }

    /// Animals use the same core with their own parameters: a deer with no shove (antlers only),
    /// a resident on its territory valuing it more than an intruder does. The resident mostly wins,
    /// and most contests still end before a fight (Parker 1974's asymmetry; display first).
    #[test]
    fn a_resident_mostly_keeps_its_ground_and_animals_display_first() {
        let deer = ContestParams { rungs: 0b1011, ..P };
        let mut kept = 0; let mut fights = 0;
        for seed in 0..300u64 {
            let mut rung: [Option<u8>; 2] = [None, None];
            let mut rounds = 0; let stake = [700, 350];
            let mut loser = 2;
            'c: for t in 0..80u32 {
                let level = rung[0].max(rung[1]);
                for i in 0..2 {
                    let mut r = rival(adult()); r.matched = rung[1 - i].map_or(0, |x| x as i32 + 1);
                    match choose(&deer, stake[i], rung[i], rung[1 - i], rounds, &adult(), &r, &Feel::default(), crate::rng::roll(seed, t, i as u32, 0xde)) {
                        Choice::Yield => { loser = i; break 'c; }
                        Choice::Hold => {}
                        Choice::Escalate(n) => { assert!(deer.can(n)); rung[i] = Some(n); }
                    }
                }
                if rung[0].max(rung[1]) == level { rounds += 1; } else { rounds = 0; }
            }
            if loser == 1 { kept += 1; }
            if rung.iter().any(|r| r.is_some_and(|x| x >= FIGHT)) { fights += 1; }
        }
        assert!(kept >= 200, "{kept}");
        assert!(fights <= 45, "{fights}");
    }

    #[test]
    fn confidence_moves_and_fades() {
        let c = after_contest(&P, 0, true);
        assert!(c > 0);
        assert!(after_contest(&P, 0, false) < 0);
        let mut d = c; for _ in 0..7 { d = decay_day(&P, d); }
        assert!(d.abs() < c / 4, "{c} {d}");
    }
}
