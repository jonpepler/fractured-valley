//! What people and animals sound like, read off what their bodies did this
//! tick ([`fv_body::Bodies`], once it has stepped). [`Creatures`] remembers how
//! each body was a tick ago and tells what has changed: a foot has come down, a
//! jaw has shut, wings have beaten. Every sound made here says whose it is, what
//! they did and when ([`Cause`]). Nothing here acts by itself, by the clock or by
//! chance: a body that does nothing is silent, and so is one that is gone.
//!
//! It only reads. A person's step, a deer's and a small animal's are the same
//! code with their own weight, feet and speed ([`crate::tread`]).

use crate::event::{Act, Cause, Event, Kind};
use crate::ground::{loose, Ground};
use crate::strike::{Crunch, Hit, Strike};
use crate::tread::{cracking, hip, told, Limb, Print, Sole};
use crate::mumble::{self, Frame};
use crate::voice::{Airway, Line};
use crate::wind;
use fv_body::body::{Body, GaitKind, Mode, Plan, Who};
use fv_body::{collapse, eat, fly, joint, walk, wild};
use fv_core::sim::Sim;
use fv_speech::{Intent, Panting, Utterance};
use fv_core::substance::{self as s, CELL_MM};
use rustc_hash::FxHashMap;

/// A body's own cell, µm.
const CELL_UM: i64 = CELL_MM * 1000;
/// One tick, µs.
const TICK_US: u32 = 50_000;

/// Where one foot is in its step.
#[derive(Clone, Default)]
struct Step {
    ground: Option<Ground>,
    heel: Print,
    ball: Print,
    /// How far through its stance it was, ‰, and how fast it came down, m/s.
    through: i64,
    speed: f64,
}

/// A body as it was a tick ago, as far as its sounds go by it.
#[derive(Clone, Default)]
struct Was {
    feet: [Step; 4],
    falling: bool,
    flying: bool,
    vel: [i64; 3],
    z: i64,
    /// How each joint of one that slumps was moving, µm a tick, up.
    joints: [i64; collapse::JOINTS],
    /// What it holds to eat, and its water, ‰; bites had; what is in its mouth, µg.
    food: (u8, i64),
    bites: u32,
    mouth: i64,
    /// Chews on this mouthful.
    chewed: u32,
    drunk: i64,
    /// Its fat and its stomach's food, to see what it burns.
    store: i128,
    stomach: i128,
    lungs: Lungs,
    seen: u64,
}

impl Was {
    /// How the body is now, to see what has changed a tick on.
    fn remember(&mut self, b: &Body, tick: u64) {
        self.falling = matches!(b.mode, Mode::Fall { .. });
        self.flying = wild::flying(b);
        (self.vel, self.z) = (b.vel, b.pos[2]);
        if let Mode::Collapse(c) = &b.mode { self.joints = core::array::from_fn(|j| c.at[j][2] - c.from[j][2]) }
        if let Mode::Eat(e) = &b.mode {
            if let Some(h) = &b.hands[e.hand] { let dry: i64 = h.solid.iter().sum(); self.food = (h.substance, h.water * 1000 / dry.max(1)) }
            (self.bites, self.mouth) = (e.bites, e.mouth_mass);
        } else { (self.bites, self.mouth) = (0, 0) }
        (self.store, self.stomach) = (b.store, b.stomach);
        self.drunk = if let Mode::Drink(d) = &b.mode { d.mass } else { 0 };
        self.seen = tick;
    }
}

/// What a body breathes, by what it burns.
#[derive(Clone, Default)]
struct Lungs {
    /// The air it needs.
    panting: Panting,
    /// Air needed since the last breath, ml.
    owed: f64,
    /// What its breath is doing, and how far it has got, µs.
    line: Option<(Line, u32)>,
    /// How far the last tick got with it.
    told: Option<Telling>,
}

/// How far someone has got with what they are doing with their breath.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Telling {
    /// The tick it began, and how many ticks into it the last one was.
    pub began: u64,
    pub at: u32,
    /// How many ticks it takes in all.
    pub of: u32,
    /// Something said or cried (or a test's act), not a breath.
    pub words: bool,
}

#[derive(Default)]
pub struct Creatures { was: FxHashMap<u64, Was> }

/// A body's airway.
pub fn airway(b: &Body) -> Airway {
    match b.build.plan {
        // (A boy's folds grow into a man's at about fifteen.)
        Plan::Biped => Airway::of_person(b.build.height, matches!(b.build.who, Who::Man { age: 15.. } | Who::Reference)),
        _ => Airway::of_mammal(b.mass() as f64 * 1e-9),
    }
}

/// A breath at rest, ml a kg of body (Stahl 1967, from memory: 7.7, in mammals
/// of every size), and how much deeper the deepest are.
const ML_PER_KG: f64 = 7.7;
const DEEPEST: f64 = 4.0;
/// Past this it breathes through its mouth too, ml/s a kg: 40 l/min in 70 kg.
const BY_MOUTH: f64 = 9.5;

/// How a body is put, for the size of its feet.
pub fn sole(b: &Body) -> Sole {
    let (kg, m) = (b.mass() as f64 * 1e-9, b.build.height as f64 * 1e-6);
    match b.build.plan {
        Plan::Biped => Sole::person(kg, m),
        // (Of the animals here only deer stand on hooves, and only they gallop
        // that way.)
        Plan::Quadruped(q) => Sole::animal(kg, 4.0, q.ladder.rungs().iter().any(|r| r.kind == GaitKind::Transverse)),
        Plan::Bird(_) => Sole::animal(kg, 2.0, false),
    }
}

/// The part of a stance after which the weight starts to go from the heel to
/// the ball, and by when it is there, ‰ [guess: the centre of pressure moves
/// forward all but evenly, and the heel is off the ground by two thirds]. The sole
/// is down flat a little after it starts.
const ROLL: [i64; 2] = [100, 700];
const FLAT: i64 = 120;
/// The least a foot comes down at, m/s: one set down, stepping round on the spot
/// [guess].
const SET_DOWN: f64 = 0.15;

/// µm a tick in m/s.
fn m_s(v: i64) -> f64 { v as f64 * 20e-6 }

impl Creatures {
    /// What `list` did in the tick just stepped.
    pub fn sense(&mut self, sim: &Sim, list: &[Body]) -> Vec<Event> {
        let mut ev = Vec::new();
        let tick = sim.world.tick;
        for b in list {
            let mut was = self.was.remove(&b.id);
            if let Some(w) = was.as_mut() { if w.seen.wrapping_add(1) == tick { self.acts(sim, list, b, w, &mut ev) } }
            let mut w = was.unwrap_or_default();
            w.remember(b, tick);
            self.was.insert(b.id, w);
        }
        if self.was.len() > list.len() { self.was.retain(|_, w| w.seen == tick) }
        ev
    }

    /// Someone says this from now on ([`crate::minds`] says what minds chose to). It
    /// breaks into their breathing, which goes on after it. A sign that isn't spoken
    /// takes the mouth too, so it ends what they were saying, and is not heard itself: false.
    pub fn say(&mut self, b: &Body, u: &Utterance, tick: u64) -> bool {
        let said = mumble::say(u, &airway(b));
        if said.is_empty() { if self.speaking(b.id) { if let Some(w) = self.was.get_mut(&b.id) { w.lungs.line = None } } return false }
        self.voice(b, if u.what.intent == Intent::CallForHelp { Act::CriesOut } else { Act::Speaks }, said, u.began, tick);
        true
    }

    /// Someone does this with their throat: what they say, or a test's act written by
    /// hand. It `began` in some tick, and it is now `tick`: who starts to listen in the
    /// middle of it hears the rest.
    pub fn voice(&mut self, b: &Body, act: Act, said: Vec<Frame>, began: u64, tick: u64) {
        // (Nobody has to have been heard before.)
        let w = self.was.entry(b.id).or_insert_with(|| { let mut w = Was::default(); w.remember(b, tick); w });
        w.lungs.line = Some((Line::says(Cause { who: b.id, act, tick: began }, airway(b), said), tick.saturating_sub(began).min(1 << 16) as u32 * TICK_US));
    }

    /// How out of breath someone is, ‰ ([`Panting::breathless`]).
    pub fn breathless(&self, who: u64) -> i32 { self.was.get(&who).map_or(0, |w| w.lungs.panting.breathless()) }

    /// Whether someone is still at what [`Creatures::voice`] had them do.
    pub fn speaking(&self, who: u64) -> bool { self.was.get(&who).and_then(|w| w.lungs.line.as_ref()).is_some_and(|l| l.0.cause.act != Act::Breathes) }

    /// How far they had got in the last tick, if they were at anything then.
    pub fn telling(&self, who: u64) -> Option<Telling> { self.was.get(&who).and_then(|w| w.lungs.told) }

    /// What is still to come of it: its ticks from the `from`th on. (For someone
    /// who listens to a world that runs slowly: a voice keeps its own pace. It is
    /// what will be heard unless something breaks into it.)
    pub fn to_come(&self, who: u64, from: u32) -> Vec<crate::voice::Sung> {
        let Some((line, _)) = self.was.get(&who).and_then(|w| w.lungs.line.as_ref()) else { return Vec::new() };
        (from..).take_while(|k| k.saturating_mul(TICK_US) < line.long_us()).map(|k| line.tick(k * TICK_US)).collect()
    }

    /// The air someone needs now, l a minute.
    pub fn air(&self, who: u64) -> f64 { self.was.get(&who).map_or(0.0, |w| w.lungs.panting.needs * 0.06) }

    fn acts(&self, sim: &Sim, list: &[Body], b: &Body, was: &mut Was, ev: &mut Vec<Event>) {
        let w = &sim.world;
        let say = |ev: &mut Vec<Event>, kind: Kind, act: Act, material: u8, at: [i64; 3], s: Strike| {
            let strength = s.energy();
            if strength <= 0 { return }
            let salt = match act { Act::Lands(k) | Act::Presses(k) | Act::Slaps(k) | Act::Slumps(k) => k as u64, _ => 9 };
            let mut e = Event::new(kind, material, at.map(|v| v as i32), strength, fv_core::rng::hash(w.seed, w.tick, b.id << 4 | salt, kind as u64));
            e.strike = Some(Box::new(s));
            e.cause = Some(Cause { who: b.id, act, tick: w.tick });
            ev.push(e);
        };
        let sole = sole(b);
        let under = |c: [i64; 3]| Ground::at(sim, c.map(|v| v.max(0) as usize));
        let of = |g: &Ground| if g.is[0] != 0 { g.is[0] } else { g.is[1] };
        let feet = b.feet_cell();
        let standing = !matches!(b.mode, Mode::Fall { .. } | Mode::Collapse(_) | Mode::Climb(_) | Mode::Lie { .. }) && !joint::carried(b) && !wild::flying(b);

        // ---- feet -----------------------------------------------------------
        let speed = (m_s(b.vel[0]) * m_s(b.vel[0]) + m_s(b.vel[1]) * m_s(b.vel[1])).sqrt();
        let c = walk::contacts(b);
        if standing && c.step > 0 && c.duty > 0 {
            let weight = b.weight_un() + joint::borne(list, b);
            for k in 0..4 {
                let Some(p) = c.plants[k] else { continue };
                let at = [p.cell[0], p.cell[1], p.cell[2] + 1];
                let step = &mut was.feet[k];
                if c.went[k] > 0 && c.u[k] < c.went[k] {
                    // It came down this long into the tick.
                    let wait = TICK_US - (TICK_US as i64 * c.u[k] / c.went[k]) as u32;
                    let g = under(p.cell);
                    // (Work short of a crack is kept for the next.)
                    let fresh = |p: &Print| Print { due: p.due, ..Print::default() };
                    *step = Step { ground: Some(g), speed: (sole.fall * speed).max(SET_DOWN), heel: fresh(&step.heel), ball: fresh(&step.ball), through: 0 };
                    // No ground is quite flat: more or less of the sole meets it
                    // at once, by the spot [guess: seven tenths of it or more].
                    let even = (700 + fv_core::rng::hash(w.seed, p.cell[0] as u64, p.cell[1] as u64, 0x736f_6c65) % 301) as f64 / 1000.0;
                    let landed = sole.heel.unwrap_or(sole.ball).even(even).land(&g, step.speed, true, None);
                    let heard = landed.as_ref().and_then(|l| told(l, wait));
                    // The horn first, then the leg on its pad.
                    let first = sole.hoof.and_then(|h| h.land(&g, step.speed, true, None)).and_then(|l| told(&l, wait));
                    if let Some(mut s) = match (first, heard) {
                        (Some(mut f), Some(s)) => { f.later.push(Hit { after_us: f.click.us, ring: Vec::new(), click: s.click, thump: s.thump, crunch: s.crunch, speed_mm_s: s.speed_mm_s }); f.mass_g = s.mass_g; Some(f) }
                        (f, s) => s.or(f),
                    } { s.wait_us = wait; say(ev, Kind::Tread, Act::Lands(k as u8), of(&g), at, s) }
                    if sole.heel.is_some() { &mut step.heel } else { &mut step.ball }.landing = landed;
                }
                let Some(g) = step.ground else { continue };
                // The weight comes on, and rolls from the heel to the ball.
                let through = c.u[k] * 1000 / c.duty;
                let load = walk_force(weight, &c, k);
                if load <= 0.0 { step.through = through; continue }
                let ball = if sole.heel.is_some() { ((through - ROLL[0]) * 1000 / (ROLL[1] - ROLL[0])).clamp(0, 1000) as f64 / 1000.0 } else { 1.0 };
                if sole.heel.is_some() && step.through < FLAT && through >= FLAT {
                    // (It is let down beside the heel, as deep.)
                    step.ball.landing = sole.ball.land(&g, step.speed, true, step.heel.landing.as_ref());
                    if let Some(s) = step.ball.landing.as_ref().and_then(|l| told(l, 0)) { say(ev, Kind::Tread, Act::Slaps(k as u8), of(&g), at, s) }
                }
                step.through = through;
                // (Each tick's cracks swell and fade over two, so that one tick's
                // run into the next's.)
                for (print, part) in [(&mut step.heel, 1.0 - ball), (&mut step.ball, ball)] {
                    if part <= 0.0 { continue }
                    let crunch = print.press(load * part, 2 * TICK_US);
                    say(ev, Kind::Tread, Act::Presses(k as u8), of(&g), at, cracking(crunch));
                }
                // And what lies there rubs as it gives, all the while.
                let rubbed = core::mem::take(&mut step.heel.rubbed) + core::mem::take(&mut step.ball.rubbed);
                if let Some(mut e) = wind::rubbed(g.is[0], rubbed, at.map(|v| v as i32)) {
                    e.cause = Some(Cause { who: b.id, act: Act::Presses(k as u8), tick: w.tick });
                    ev.push(e);
                }
            }
        }

        // ---- a body coming down ---------------------------------------------
        let below = [feet[0], feet[1], feet[2] - 1];
        let kg = b.mass() as f64 * 1e-9;
        let pad = hip(if b.build.plan == Plan::Biped { b.build.height as f64 / 1.7e6 } else { crate::strike::cube_root(kg / 70.0) });
        // `share` of it strikes there at `speed`.
        let strikes = |share: f64, speed: f64, g: &Ground| Limb { kg: share * kg, pad }.land(g, speed, false, None).and_then(|l| told(&l, 0));
        // (One who dies in the air stops falling as one piece there and slumps the
        // rest of the way, joint by joint: that is no landing.)
        let gone = b.faint == fv_body::wounds::Faint::Dying || matches!(b.mode, Mode::Collapse(_));
        let met = !matches!(b.mode, Mode::Fall { .. } | Mode::Climb(_)) && !joint::carried(b) && (!gone || fv_body::ground::support(w, feet[0], feet[1], feet[2] - 1, 1, 1).is_some());
        if was.falling && met && b.vel == [0; 3] {
            let down = m_s(was.vel[2].min(0));
            let speed = (down * down + 2.0 * 9.806_65 * ((was.z - b.pos[2]).max(0) as f64 * 1e-6)).sqrt();
            let g = under(below);
            if let Some(s) = strikes(0.4, speed, &g) { say(ev, Kind::Tread, Act::ComesDown, of(&g), feet, s) }
        }
        if was.flying && !wild::flying(b) && met {
            // On its feet, legs giving as in any step.
            let g = under(below);
            let both = Limb { kg: sole.ball.kg * 2.0, ..sole.ball.even(2.0) };
            if let Some(s) = both.land(&g, m_s(was.vel[2].min(0)).abs().max(SET_DOWN), true, None).and_then(|l| told(&l, 0)) { say(ev, Kind::Tread, Act::ComesDown, of(&g), feet, s) }
        }
        if let Mode::Collapse(c) = &b.mode {
            for j in 0..collapse::JOINTS {
                // A joint that was coming down and is stopped has struck.
                let now = c.at[j][2] - c.from[j][2];
                let v = -m_s(was.joints[j]);
                if v < 0.4 || now < was.joints[j] / 4 { continue }
                let cell = c.at[j].map(|v| v.div_euclid(CELL_UM));
                let floor = fv_body::ground::support(w, cell[0], cell[1], cell[2], 1, 3).map_or(below, |z| [cell[0], cell[1], z]);
                let g = under(floor);
                if let Some(s) = strikes(JOINT_KG[j], v, &g) { say(ev, Kind::Tread, Act::Slumps(j as u8), of(&g), cell, s) }
            }
        }

        // ---- through plants -------------------------------------------------
        let v = (speed * 1000.0) as i64;
        if standing && v > 0 {
            // Legs, a ninth as thick as they are long [guess], in two tracks (an
            // animal's hind feet follow its fore feet), and as fast as they swing.
            let wide = 2 * b.build.leg / 1000 / 9;
            let swing = v * walk::GAIT_P / (walk::GAIT_P - c.duty).max(walk::GAIT_P / 10);
            let mut met = [0i64; 3];
            for z in 0..(b.build.leg / CELL_UM + 1) {
                let Some(c) = cell(sim, [feet[0], feet[1], feet[2] + z]) else { break };
                if !c.has_solid() || !loose(c.substance) { continue }
                if let Some(i) = wind::PLANTS.iter().position(|p| *p == c.substance) { met[i] += c.solid_mass().0 }
            }
            for (i, ug) in met.into_iter().enumerate() {
                if let Some(mut e) = wind::brushed(wind::PLANTS[i], (ug as i128 * wide as i128 * v as i128 / (CELL_MM * CELL_MM) as i128) as i64, swing, feet.map(|v| v as i32)) {
                    e.cause = Some(Cause { who: b.id, act: Act::Brushes, tick: w.tick });
                    ev.push(e);
                }
            }
        }

        // ---- wings ----------------------------------------------------------
        if let (Some(wing), Mode::Fly(f)) = (b.build.wing(), &b.mode) {
            if f.stage == fly::Stage::Air && !f.bound {
                // Two sweeps of 2 rad a beat, at two thirds of the way out.
                let (flap, on) = (wing.flap_mhz * 4 * (wing.span / 1000) / 3000, crate::event::isqrt(b.vel.iter().map(|v| v * v).sum()) * 20 / 1000);
                let beat = wind::Beat { mhz: wing.flap_mhz, mm_s: crate::event::isqrt(flap * flap + on * on), chord_mm: wing.span / 5000 };
                if let Some(mut e) = wind::wing(beat, wing.span / 1000, feet.map(|v| v as i32)) {
                    e.cause = Some(Cause { who: b.id, act: Act::Flaps, tick: w.tick });
                    ev.push(e);
                }
            }
        }

        self::breathe(b, was, sim, ev);

        // ---- the mouth ------------------------------------------------------
        let head = mouth(b);
        let mut crunch = |kind, act, c: Crunch| say(ev, kind, act, was.food.0, head, cracking(c));
        let now = if let Mode::Eat(e) = &b.mode { Some(e) } else { None };
        if let Some(e) = now {
            if e.bites > was.bites { crunch(Kind::Mouth, Act::Bites, chew(was.food, 1000, kg)); was.chewed = 0 }
            else if was.mouth > 0 && e.mouth_mass > 0 && eat::jaw(e) == 1000 {
                // Chewed small and wet, it cracks less and less; and the lips are shut.
                was.chewed += 1;
                let left = 1000 - 1000 * e.tick.saturating_sub(eat::BITE_AT) as i64 / e.chew.max(1) as i64;
                let mut c = chew(was.food, left.max(0), kg);
                c.pj /= SHUT;
                crunch(Kind::Mouth, Act::Chews, c);
            }
        }
        let gone = was.mouth - now.map_or(0, |e| e.mouth_mass);
        if was.mouth > 0 && gone > 0 { crunch(Kind::Mouth, Act::Swallows, gulp(gone)) }
        if let Mode::Drink(d) = &b.mode { if d.mass > was.drunk { crunch(Kind::Mouth, Act::Swallows, gulp(d.mass - was.drunk)) } }
    }
}

/// Where a body's mouth is, cells.
fn mouth(b: &Body) -> [i64; 3] { fv_body::breath::mouth_at(b).map(|v| v.div_euclid(CELL_UM)) }

/// Its breath: the air it needs goes by what it burns, and when a breath's worth is
/// owed it takes one.
///
/// (fv-body takes its oxygen from the world once a second for the same fuel; how
/// that is cut into breaths it doesn't say, so that is worked out here.)
fn breathe(b: &Body, was: &mut Was, sim: &Sim, ev: &mut Vec<Event>) {
    let l = &mut was.lungs;
    // J in the tick: what has left its fat, and its food (2·10⁻¹⁹ J each).
    let burnt = ((was.store - b.store) + (was.stomach - b.stomach).max(0)).max(0) as f64 * 2e-19;
    l.panting.tick(burnt, b.basal_q() as f64 * 2e-19);
    let Panting { needs, rest } = l.panting;
    // Who is out of their senses says no more.
    if b.faint != fv_body::wounds::Faint::No && l.line.as_ref().is_some_and(|l| matches!(l.0.cause.act, Act::Speaks | Act::CriesOut)) { l.line = None }
    // A body that burns nothing takes no breath, and is through with the one it
    // was at.
    if burnt <= 0.0 {
        l.told = None;
        if l.line.as_ref().is_some_and(|l| l.0.cause.act == Act::Breathes) { l.line = None }
        if l.line.is_none() { return }
    } else {
        l.owed += needs * 0.05;
    }
    let kg = b.mass() as f64 * 1e-9;
    // Harder breathing is deeper and faster by turns: each by the root of it.
    let ml = ML_PER_KG * kg * (needs / rest).sqrt().clamp(0.5, DEEPEST);
    if burnt > 0.0 && l.line.is_none() && l.owed >= ml && !matches!(b.mode, Mode::Drink(_)) {
        l.owed -= ml;
        let us = (ml / needs * 1e6) as u32;
        let a = airway(b);
        // (Tenths of a ml are enough for a vole's.)
        l.line = Some((Line::new(Cause { who: b.id, act: Act::Breathes, tick: sim.world.tick }, a, a.breath((ml + 0.5) as i32, us.max(100_000), needs > BY_MOUTH * kg)), 0));
    }
    l.told = None;
    let Some((line, at)) = l.line.as_mut() else { return };
    let sung = line.tick(*at);
    let cause = line.cause;
    l.told = Some(Telling { began: cause.tick, at: *at / TICK_US, of: line.long_us().div_ceil(TICK_US).max(1), words: cause.act != Act::Breathes });
    *at += TICK_US;
    let strength: i64 = sung.bands().iter().sum();
    if *at >= line.long_us() {
        // (Air spoken with has been breathed too.)
        if cause.act != Act::Breathes { l.owed = (l.owed - line.air()[0] as f64).max(0.0) }
        l.line = None;
    }
    if strength <= 0 { return }
    let w = &sim.world;
    let mut e = Event::new(Kind::Voice, 0, mouth(b).map(|v| v as i32), strength, fv_core::rng::hash(w.seed, w.tick, b.id, 14));
    e.sung = Some(Box::new(sung));
    // (The act began when it began; this is the tick it is heard from.)
    e.cause = Some(Cause { tick: w.tick, ..cause });
    ev.push(e);
}

/// What each joint of one that slumps brings down, as a share of the body:
/// `fv_body::collapse`'s own points.
const JOINT_KG: [f64; collapse::JOINTS] = [0.075, 0.160, 0.350, 0.330, 0.085];

/// What a closed mouth lets through of a chew's cracking: 20 dB less [guess].
const SHUT: i64 = 100;

/// One close of the jaw on `food` (a substance and its water, ‰), with `left` ‰
/// of its crispness still there, by someone `kg` heavy.
///
/// The jaw shuts with about 120 N over 5 mm in a grown person (the usual range
/// is 70 to 150 N, from memory), less in a small one. How much of that is heard
/// goes by dryness, as when it is trodden on ([`crate::ground::tangle`]): dry
/// food cracks, wet food tears. Wood stores more before each crack than a leaf:
/// strength² ÷ 2 × stiffness, for a splinter of a tenth of a cm³, 8 mJ.
fn chew(food: (u8, i64), left: i64, kg: f64) -> Crunch {
    let j = 0.6 * kg / 70.0;
    let dry = ((250 - food.1) as f64 / 150.0).clamp(0.0, 1.0) * left as f64 / 1000.0;
    let (crack, hz) = if matches!(food.0, s::WOOD | s::KINDLING) { (0.008, 4_000.0) } else { (0.08, 3_000.0) };
    Crunch { us: 250_000, pj: (j * (100.0 + 900.0 * dry) * 1e3) as i64, cracks: (j / crack).max(1.0) as u32, hz: (hz * (0.4 + 0.6 * dry)) as u32 }
}

/// `ug` going down: the throat squeezes it at some 13 kPa (from memory), and a
/// thousand-millionth of that work is heard, as a few low bubbles [guess].
fn gulp(ug: i64) -> Crunch { Crunch { us: 300_000, pj: ug / 1_000_000 * 13, cracks: 3, hz: 400 } }

/// What a foot bears this tick, N: `fv_body`'s own, the half-sine of its stance.
fn walk_force(weight: i64, c: &walk::Contacts, k: usize) -> f64 { fv_body::stance_force(weight, c, k) as f64 * 1e-6 }

/// A cell of the world, held or not.
fn cell(sim: &Sim, at: [i64; 3]) -> Option<fv_core::cell::Cell> {
    let w = &sim.world;
    if !w.inside(at[0], at[1], at[2]) { return None }
    let [x, y, z] = at.map(|v| v as usize);
    // (What the world doesn't hold it keeps the solids of, once asked: making the
    // ground afresh for each cell a leg goes through took 5 ms with ten walkers.)
    Some(*w.get(x, y, z))
}
