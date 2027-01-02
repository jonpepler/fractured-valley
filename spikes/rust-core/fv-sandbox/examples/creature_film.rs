//! Films of people and animals with the sound the same run made (see `film`).
//! Every sound of theirs is read off what their bodies did, and the screen says
//! whose it is, what they did and in which tick.
//!
//!   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
//!     cargo run --release -p fv-sandbox --example creature_film -- OUT_DIR SCENE...

#[path = "film/mod.rs"]
mod film;

use film::{Film, SR, W};
use fv_body::{body::*, units::*, Act as Does, Bodies};
use fv_core::cell::Cell;
use fv_core::sim::Sim;
use fv_core::substance::*;
use fv_core::units::celsius;
use fv_render::Camera;
use fv_sound::creatures::Creatures;
use fv_sound::ground::Ground;
use fv_sound::minds;
use fv_sound::scenes::{field, path, Lie};
use fv_sound::{hear_in, Act, ByHand, Ears, Event, Heard, Kind, Rooms};
use fv_speech::{Intent, Manner, Meaning, Topic, Utterance};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (out, scenes) = args.split_first().expect("OUT_DIR SCENE...");
    for s in scenes {
        match s.as_str() {
            "person-walks" => person(out, s, 1.4, "walks"),
            "person-runs" => person(out, s, 3.0, "runs"),
            "deer-and-small" => animals(out),
            "eating" => eating(out),
            "wings-and-fall" => wings_and_fall(out),
            "two-talk" => two_talk(out),
            "closer" => closer(out),
            "cry-for-help" => cry(out),
            "breathing" => breathing(out),
            "test-by-hand" => by_hand(out),
            other => panic!("no scene {other}"),
        }
    }
}

/// One small world with bodies in it, listened to and drawn.
struct Stage { sim: Sim, bodies: Bodies, ears: Ears, creatures: Creatures, rooms: Rooms, viewer: fv_core::view::Viewer }

impl Stage {
    fn new(f: &mut Film, sim: Sim) -> Stage {
        let mut s = Stage { sim, bodies: Bodies::default(), ears: Ears::new(), creatures: Creatures::default(), rooms: Rooms::default(), viewer: fv_core::view::Viewer::new() };
        Ears::listen(&mut s.sim);
        s.ears.sense(&s.sim);
        f.synth = fv_sound::synth::Synth::new(SR);
        f.synth.volume = 0.01;
        f.r.set_sky(&s.sim.sky);
        f.r.exposure.fixed = Some(200.0);
        s
    }
    fn step(&mut self, ear: [i32; 3]) -> (Vec<Event>, Vec<Heard>) {
        self.bodies.write_loads(&mut self.sim.world);
        self.sim.step();
        self.bodies.step(&mut self.sim);
        let mut ev = self.ears.sense(&self.sim);
        ev.extend(self.creatures.sense(&self.sim, &self.bodies.list));
        let h = hear_in(&self.sim.world, &mut self.rooms, ear, &ev, 24);
        (ev, h)
    }
    fn picture(&mut self, f: &mut Film, cam: &Camera) -> Vec<u8> {
        let w = &self.sim.world;
        let mut l = fv_draw::Living { tick: w.tick, figures: self.bodies.figures(Some(w), w.tick, 0.0), ..Default::default() };
        // (Leaves on the ground drawn as litter, not as a crown.)
        for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx { if w.get(x, y, z).substance == LEAVES { l.foliage.push(fv_draw::Leafy { at: [x as i32, y as i32, z as i32], hue: 210, stress: 200, fill: 255, litter: 0 }) } } } }
        f.r.set_living(l);
        f.r.render(&self.viewer.view_sim(&self.sim), cam)
    }
    fn at(&self, id: u64) -> [i32; 3] { self.bodies.list.iter().find(|b| b.id == id).map_or([0; 3], |b| b.pos.map(|v| v.div_euclid(CELL) as i32)) }
    fn end(self) { assert_eq!((self.sim.energy_gap(), self.sim.mass_gap(), self.sim.first_impossible()), (0, 0, None)) }
}

/// What the ground is, in words and numbers.
fn ground(g: &Ground, lie: Lie) -> String {
    let kpa = |p: Option<fv_sound::ground::Pack>| p.map_or(0.0, |p| p.give / 1e3);
    match (lie, g.top) {
        (Lie::Rock, _) => "Bare rock: nothing in it packs or cracks".into(),
        (Lie::Soil(w), _) => format!("Soil with {} % water by weight gives at {:.0} kPa", w / 10, kpa(g.pack)),
        (Lie::Grass, Some(t)) => format!("{:.0} cm of live grass over soil that gives at {:.0} kPa", t.deep * 100.0, kpa(g.pack)),
        (_, Some(t)) => format!("{:.0} cm of dry leaves, {:.1} % of it solid, over soil", t.deep * 100.0, t.solid * 100.0),
        _ => String::new(),
    }
}

fn foot(b: &Body, k: u8) -> &'static str {
    match (b.build.plan, k) { (Plan::Biped, 0) => "left foot", (Plan::Biped, _) => "right foot", (Plan::Bird(_), _) => "feet", (_, 0) => "left hind foot", (_, 1) => "left fore foot", (_, 2) => "right hind foot", _ => "right fore foot" }
}

/// Say on the screen whose sounds these are and what made them.
fn say_acts(f: &mut Film, name: &str, b: &Body, ev: &[Event], heard: &[Heard], loud: &mut [f64; 2]) {
    let mut pressed = (0, 0u32, 0i64);
    for e in ev {
        let Some(c) = e.cause.filter(|c| c.who == b.id) else { continue };
        let s = e.strike.as_deref();
        match (c.act, s) {
            (Act::Lands(k), Some(s)) => {
                let what = if s.later.is_empty() { format!("{:.0} ms", s.click.us as f64 / 1e3) } else { "horn first".into() };
                f.say(1, format!("Tick {}: {name}'s {} lands at {:.1} m/s; {} stop with it, {}", c.tick, foot(b, k), s.speed_mm_s as f64 / 1e3, mass(s.mass_g), what));
                (loud[1], loud[0]) = (loud[0].max(loud[1] - 1.0), 0.0);
            }
            (Act::Presses(k), Some(s)) => { pressed = (k, pressed.1 + s.crunch.cracks, c.tick as i64) }
            _ => {}
        }
    }
    if pressed.1 > 0 { f.say(2, format!("Tick {}: weight comes onto the {}: {} crack{} as it packs", pressed.2, foot(b, pressed.0), pressed.1, if pressed.1 == 1 { "" } else { "s" })) }
    loud[0] = loud[0].max(level(heard, |h| h.cause.is_some()));
}

fn mass(g: u32) -> String { if g >= 1000 { format!("{:.1} kg", g as f64 / 1e3) } else { format!("{g} g") } }

/// The level of this tick's voices `of` picks at the ears, a one-shot spread
/// over a tenth of a second, dB.
fn level(heard: &[Heard], of: impl Fn(&Heard) -> bool) -> f64 {
    10.0 * heard.iter().filter(|h| of(h)).map(|h| h.total() as f64 * if h.kind.transient() { 10.0 } else { 1.0 }).sum::<f64>().max(1.0).log10()
}

const LEVEL: &str = "at the listener, 2.5 m off";

/// The same man, walking or running over four grounds, then the quiet ones again.
fn person(out: &str, name: &str, v: f64, does: &str) {
    let mut f = Film::new(out, name);
    f.note("He was placed and sent across by hand; every step is his body's own.");
    let all = [(Lie::Grass, "grass"), (Lie::Litter, "dry leaves"), (Lie::Soil(300), "wet soil"), (Lie::Rock, "rock")];
    for (lie, on, louder) in all.iter().map(|a| (a.0, a.1, false)).chain([all[0], all[3]].iter().map(|a| (a.0, a.1, true))) {
        f.part(louder);
        let mut s = Stage::new(&mut f, path(lie).0);
        let id = s.bodies.place(if v > 2.0 { 6 } else { 24 }, 16, 7, Build::MAN, &s.sim.world);
        s.creatures.sense(&s.sim, &s.bodies.list);
        s.bodies.act(id, Does::WalkTo { goal: [94 * CELL, 16 * CELL + CELL / 2], speed: mm_s((v * 1000.0) as i64) }, &mut s.sim);
        f.title(&format!("A man of 65 kg {does} at {v} m/s on {on}{}", if louder { ", again, louder" } else { "" }));
        for r in 0..4 { f.say(r, "") }
        f.say(0, ground(&Ground::at(&s.sim, [48, 16, 3]), lie));
        let mut loud = [0.0; 2];
        for k in 0..if v > 2.0 { 56 } else { 76 } {
            let at = s.at(id);
            let (ev, h) = s.step([at[0], at[1] - 20, at[2] + 14]);
            // (A stride and more to get going.)
            if k < 6 { continue }
            let b = s.bodies.list[0].clone();
            say_acts(&mut f, "the man", &b, &ev, &h, &mut loud);
            if k % 5 == 0 { f.say(3, format!("Loudest of this step or the last: {:.0} dB {LEVEL}", loud[0].max(loud[1]))) }
            let cam = Camera { centre: [at[0].clamp(20, 76), 16, 9], scale: 12 };
            let px = s.picture(&mut f, &cam);
            f.tick(&ev, &h, &px);
        }
        s.end();
    }
    f.end(false);
}

/// A bank vole's 25 g in a hare's build: fv-body has no vole.
fn vole() -> Build {
    let h = Build::HARE;
    let r = |v: i64| v * 193 / 1000; // (25 g / 3.5 kg)^(1/3)
    let Plan::Quadruped(q) = h.plan else { unreachable!() };
    Build { height: r(h.height), leg: r(h.leg), mass: 25_000_000, fat: 2_000_000, plan: Plan::Quadruped(Quad { body: r(q.body), half_width: r(q.half_width), max_hz: 10_000, ..q }), ..h }
}

fn animals(out: &str) {
    let mut f = Film::new(out, "deer-and-small");
    f.note("They were placed and sent across by hand; every step is their bodies' own.");
    f.note("fv-body has no vole: this is a hare's body made as small as one, with its gait.");
    let deer = (Build::DEER, "A roe deer of 25 kg walks", "the deer", 1.2, 90, 8);
    let hare = (Build::HARE, "A hare of 3.5 kg hops", "the hare", 1.0, 80, 14);
    let small = (vole(), "A vole of 25 g hops", "the vole", 0.35, 80, 30);
    for (a, louder) in [(deer, false), (hare, false), (small, false), (hare, true), (small, true)] {
        let (build, title, name, v, ticks, scale) = a;
        f.part(louder);
        let mut s = Stage::new(&mut f, path(Lie::Litter).0);
        let id = s.bodies.place(30, 16, 7, build, &s.sim.world);
        s.creatures.sense(&s.sim, &s.bodies.list);
        s.bodies.act(id, Does::WalkTo { goal: [94 * CELL, 16 * CELL + CELL / 2], speed: mm_s((v * 1000.0) as i64) }, &mut s.sim);
        f.title(&format!("{title} at {v} m/s on dry leaves{}", if louder { ", again, louder" } else { "" }));
        for r in 0..4 { f.say(r, "") }
        f.say(0, ground(&Ground::at(&s.sim, [48, 16, 3]), Lie::Litter));
        let mut loud = [0.0; 2];
        for k in 0..ticks {
            let at = s.at(id);
            let (ev, h) = s.step([at[0], at[1] - 20, at[2] + 14]);
            if k < 6 { continue }
            let b = s.bodies.list[0].clone();
            say_acts(&mut f, name, &b, &ev, &h, &mut loud);
            if k % 5 == 0 { f.say(3, format!("Loudest of this step or the last: {:.0} dB {LEVEL}", loud[0].max(loud[1]))) }
            let px = s.picture(&mut f, &Camera { centre: [at[0], 16, 7], scale });
            f.tick(&ev, &h, &px);
        }
        s.end();
    }
    f.end(false);
}

/// Someone takes a handful of what is before them and eats it, twice.
fn eating(out: &str) {
    let mut f = Film::new(out, "eating");
    f.note("She was placed and told to eat by hand; bites and chews are her body's own.");
    f.note("Grass, which is poor food for her, stands in for a crisp bite and a soft one.");
    for (water, title) in [(60, "A woman of 51 kg bites and chews dry grass"), (2_000, "The same woman bites and chews wet grass")] {
        let (mut sim, _) = path(Lie::Soil(150));
        let c = Cell::solid_of(GRASS, 1000, water, celsius(15), &sim.world.subs);
        sim.world.set(26, 16, 4, c);
        // (Set before the start, so it is in the world's books from the first tick.)
        let sim = Sim::new(sim.world, sim.sky);
        f.part(water == 2_000);
        let mut s = Stage::new(&mut f, sim);
        s.sim.flow.wind_mean = [0, 0];
        let id = s.bodies.place(24, 16, 6, Build::WOMAN, &s.sim.world);
        s.creatures.sense(&s.sim, &s.bodies.list);
        f.title(title);
        for r in 0..4 { f.say(r, "") }
        s.bodies.act(id, Does::Take { cell: [26, 16, 4], hand: 0 }, &mut s.sim);
        let (mut from, mut k, mut loud, mut chews) = (None, 0, 0.0f64, 0);
        loop {
            let at = s.at(id);
            let (ev, h) = s.step([at[0], at[1] - 10, at[2] + 14]);
            k += 1;
            assert!(k < 900, "she never ate");
            if from.is_none() {
                if s.bodies.list[0].mode != Mode::Stand { continue }
                // A mouthful or so of it, as she stands with it in her hand.
                if let Some(h) = s.bodies.list[0].hands[0] { f.say(0, format!("In her hand: {} g, {} % of it water", h.mass() / 1_000_000, h.water * 100 / h.mass().max(1))) }
                assert_eq!(s.bodies.act(id, Does::Eat { hand: 0 }, &mut s.sim), None);
                from = Some(k);
                continue;
            }
            for e in ev.iter().filter(|e| e.kind == Kind::Mouth) {
                let c = e.cause.expect("a cause");
                let cr = e.strike.as_ref().map_or(0, |s| s.crunch.cracks);
                match c.act {
                    Act::Bites => f.say(1, format!("Tick {}: she bites: {cr} cracks, {:.0} nJ of sound", c.tick, e.strength as f64 * 1e-3)),
                    Act::Chews => { chews += 1; f.say(2, format!("Tick {}: she chews (number {chews}), lips shut: {:.1} nJ of sound", c.tick, e.strength as f64 * 1e-3)) }
                    _ => f.say(2, format!("Tick {}: she swallows", c.tick)),
                }
                loud = loud.max(level(&h, |h| h.kind == Kind::Mouth));
                f.say(3, format!("Loudest so far {loud:.0} dB, this one {:.0} dB, at the listener 1.6 m off", level(&h, |h| h.kind == Kind::Mouth)));
            }
            let px = s.picture(&mut f, &Camera { centre: [25, 16, 11], scale: 14 });
            f.tick(&ev, &h, &px);
            if k - from.unwrap() > 220 { break }
        }
        s.end();
    }
    f.end(false);
}

/// A great tit takes off and lands; a man dies where he stands and comes down.
fn wings_and_fall(out: &str) {
    let mut f = Film::new(out, "wings-and-fall");
    f.note("Both were placed and started by hand; the wingbeats and the fall are the bodies' own.");
    for (bird, louder) in [(true, true), (false, false)] {
        f.part(louder);
        let mut s = Stage::new(&mut f, path(Lie::Soil(150)).0);
        let id = s.bodies.place(if bird { 24 } else { 46 }, 16, 6, if bird { Build::GREAT_TIT } else { Build::MAN }, &s.sim.world);
        s.creatures.sense(&s.sim, &s.bodies.list);
        f.title(if bird { "A great tit of 18 g takes off, flies and lands" } else { "A man of 65 kg dies on his feet and comes down on soil" });
        for r in 0..4 { f.say(r, "") }
        for k in 0..if bird { 60 } else { 90 } {
            if k == 10 { if bird { s.bodies.act(id, Does::FlyTo { goal: [70 * CELL, 16 * CELL + CELL / 2, 4 * CELL] }, &mut s.sim); } else { assert!(s.bodies.collapse(id, &s.sim)) } }
            let at = s.at(id);
            let ear = if bird { [48, 6, 14] } else { [46, -4, 18] };
            let (ev, h) = s.step(ear);
            for e in &ev {
                let Some(c) = e.cause else { continue };
                match (c.act, &e.strike) {
                    (Act::Flaps, _) => { if let fv_sound::event::How::Beat(b) = &e.how { f.say(1, format!("Tick {}: its wings beat {} times a second, {:.1} m/s through the air", c.tick, b.mhz / 1000, b.mm_s as f64 / 1e3)); f.say(3, format!("{:.0} dB at the listener", level(&h, |h| h.kind == Kind::Wing))) } }
                    (Act::ComesDown, Some(s)) => f.say(2, format!("Tick {}: it lands at {:.1} m/s", c.tick, s.speed_mm_s as f64 / 1e3)),
                    (Act::Slumps(j), Some(st)) => { f.say(1 + (j as usize % 2), format!("Tick {}: his {} strike{} the ground at {:.1} m/s with {:.0} kg", c.tick, ["ankles", "knees", "hips", "chest", "head"][j as usize], if j < 3 { "" } else { "s" }, st.speed_mm_s as f64 / 1e3, st.mass_g as f64 / 1e3)); f.say(3, format!("{:.0} dB at the listener, 2.5 m off", level(&h, |h| h.kind == Kind::Tread))) }
                    _ => {}
                }
            }
            let px = s.picture(&mut f, &Camera { centre: if bird { [at[0], 16, at[2].max(6)] } else { [46, 16, 8] }, scale: if bird { 20 } else { 10 } });
            f.tick(&ev, &h, &px);
        }
        s.end();
    }
    f.end(false);
}

/// What a voice is doing, for the screen: "her folds, 9.7 mm long, swing at 220 Hz".
fn say_voice(f: &mut Film, row: usize, b: &Body, whose: &str, ev: &[Event]) {
    for e in ev {
        let (Some(c), Some(s)) = (e.cause.filter(|c| c.who == b.id), &e.sung) else { continue };
        let fv_sound::voice::Source::Folds(um) = fv_sound::creatures::airway(b).source;
        f.say(row, match &s.said {
            Some(m) if m[2].air < 900 => format!("Tick {}: {whose} folds, {:.1} mm long, swing at {} Hz", c.tick, um as f64 / 1e3, m[2].dhz / 10),
            Some(_) => format!("Tick {}: air rushing, {whose} folds apart", c.tick),
            None => format!("Tick {}: {} ml/s of air through {whose} throat", c.tick, s.moments[..5].iter().map(|m| m.flow).max().unwrap_or(0)),
        });
    }
}

/// How something is said, for the screen.
fn say_manner(h: &Manner) -> String { format!("{} dB; warmth {:+.1}, mood {:+.1}, stirred {:+.1}, breathless {:.1}", h.db, h.warmth as f64 / 1e3, h.mood as f64 / 1e3, h.stirred as f64 / 1e3, h.breathless as f64 / 1e3) }

/// Two of mind-lab's villagers: one asks the other for food, as its mind chose, and
/// the other answers, as its own did.
fn two_talk(out: &str) {
    use fv_mind_lab::wild::sim::{expand_mode, Sim as Minds, Spec, GAME_ARM};
    let build = |seed| Minds::build(&Spec::new(&expand_mode(&format!("{GAME_ARM}+small+v1+p6+w0")), seed, 40));
    // The first time, in some village's first weeks, that one asks another within
    // 11 m for food and is answered within a quarter of an hour.
    let found = (1..30u64).find_map(|seed| {
        let mut m = build(seed);
        let order: Vec<usize> = (0..m.folk.len()).collect();
        let mut asked: Option<(u64, usize, usize)> = None;
        while m.w.t < 30 * 86_400 {
            let before = m.w.t;
            m.step(1, &order);
            for u in minds::said(&m.w) {
                let Some(to) = m.w.bodies.iter().position(|b| b.face == u.to) else { continue };
                let (a, b) = (&m.w.bodies[u.by], &m.w.bodies[to]);
                let near = (2..=11).contains(&(a.x - b.x).abs().max((a.y - b.y).abs())) && m.w.age(u.by) > 8 * 365 && m.w.age(to) > 8 * 365;
                if let Some((t, by, whom)) = asked { if matches!(u.what, Some(fv_mind_lab::people::talk::Say::TellFood(_))) && (u.by, to) == (whom, by) && before - t <= 900 && near { return Some((seed, t)) } }
                if near && u.what == Some(fv_mind_lab::people::talk::Say::AskFood) { asked = Some((before, u.by, to)) }
            }
        }
        None
    });
    let (seed, start) = found.expect("nobody ever answers");
    println!("village {seed}, from {start} s");
    let mut m = build(seed);
    let order: Vec<usize> = (0..m.folk.len()).collect();
    while m.w.t < start { m.step(1, &order) }
    let mut f = Film::new(out, "two-talk");
    f.note("Their minds chose what to say, to whom and how loud. Minds step every 4 minutes.");
    f.note("They were given bodies here by hand, as far apart as on their minds' own map.");
    f.title("Two villagers talk: one asks, the other answers");
    let mut s = Stage::new(&mut f, field(Lie::Grass, 128, 32).0);
    let mut placed: Vec<(usize, u64)> = Vec::new();
    // Until both have spoken to each other.
    let mut spoken = 0;
    let mut pair = [usize::MAX; 2];
    while spoken < 2 {
        m.step(1, &order);
        for u in minds::said(&m.w) {
            let to = m.w.bodies.iter().position(|b| b.face == u.to).unwrap_or(usize::MAX);
            let ask = matches!(u.what, Some(fv_mind_lab::people::talk::Say::AskFood));
            if spoken == 0 && (!ask || to > 5 || m.w.age(to) <= 8 * 365 || m.w.age(u.by) <= 8 * 365) || spoken == 1 && (u.by, to) != (pair[1], pair[0]) { continue }
            let far = |a: usize, b: usize| (((m.w.bodies[a].x - m.w.bodies[b].x).pow(2) + (m.w.bodies[a].y - m.w.bodies[b].y).pow(2)) as f64).sqrt();
            if spoken == 0 {
                pair = [u.by, to];
                let d = (far(u.by, to) * 10.0).round() as i64;
                for (k, i) in pair.into_iter().enumerate() {
                    let age = (m.w.age(i).max(0) / 365) as u8;
                    let id = s.bodies.place(64 - d / 2 + k as i64 * d, 16, 7, Build::villager(m.w.ext3.female[i], age), &s.sim.world);
                    if let Some(b) = s.bodies.get_mut(id) { b.facing = [if k == 0 { 1000 } else { -1000 }, 0] }
                    placed.push((i, id));
                }
                s.creatures.sense(&s.sim, &s.bodies.list);
                for _ in 0..10 { s.step([64, 16, 20]); }
            }
            let who = |i: usize| format!("villager {i} ({} of {})", if m.w.ext3.female[i] { if m.w.age(i) / 365 < 18 { "a girl" } else { "a woman" } } else if m.w.age(i) / 365 < 18 { "a boy" } else { "a man" }, m.w.age(i) / 365);
            let id = placed.iter().find(|p| p.0 == u.by).unwrap().1;
            let b = s.bodies.list.iter().find(|b| b.id == id).unwrap().clone();
            let t = m.w.t;
            let said = minds::utterance(&m, &u, s.sim.world.tick, |i| placed.iter().find(|p| p.0 == i).map(|p| p.1), |b| s.creatures.breathless(b)).expect("they have bodies");
            f.say(0, format!("Day {}, {:02}:{:02}: {} {}, {:.1} m from villager {to}", t / 86_400, t / 3600 % 24, t / 60 % 60, who(u.by), said.what.plain(), far(pair[0], pair[1])));
            f.say(1, format!("In that mind: {}", say_manner(&said.how)));
            f.say(2, "");
            assert!(s.creatures.say(&b, &said, said.began));
            let mut loud = 0.0f64;
            for k in 0..64 {
                let (ev, h) = s.step([64, 8, 18]);
                say_voice(&mut f, 2, &b, if m.w.ext3.female[u.by] { "her" } else { "his" }, &ev);
                loud = loud.max(level(&h, |h| h.kind == Kind::Voice));
                if k % 4 == 0 { f.say(3, format!("Loudest so far {loud:.0} dB at the listener, half way between them")) }
                // Both of them first, and then whoever speaks.
                let speaker = s.at(b.id);
                let px = s.picture(&mut f, &if spoken == 0 && k < 16 { Camera { centre: [64, 16, 13], scale: 3 } } else { Camera { centre: [speaker[0], 16, 13], scale: 11 } });
                f.tick(&ev, &h, &px);
            }
            spoken += 1;
            if spoken == 2 { break }
        }
        assert!(m.w.t < start + 1_800, "nobody answered");
    }
    s.end();
    f.end(false);
}

/// The same few words at five zooms: the closer the view, the louder and clearer.
fn closer(out: &str) {
    let mut f = Film::new(out, "closer");
    f.title("Zooming in: the same talk, louder and clearer");
    f.note("What they say is written by hand here: 60 dB at 1 m, as in plain talk. A light breeze blows.");
    let (nx, ny) = (128usize, 128usize);
    let mut s = Stage::new(&mut f, field(Lie::Grass, nx, ny).0);
    s.sim.flow.wind_mean = [1_500, 500];
    let ids: Vec<u64> = [(Build::WOMAN, 57i64, 1_000), (Build::MAN, 71, -1_000)].into_iter().map(|(b, x, face)| { let id = s.bodies.place(x, 64, 7, b, &s.sim.world); s.bodies.get_mut(id).unwrap().facing = [face, 0]; id }).collect();
    s.creatures.sense(&s.sim, &s.bodies.list);
    for _ in 0..40 { s.step([64, 64, 23]); }
    for scale in [1u32, 2, 4, 8, 14] {
        let up = fv_sound::ears_up(W / scale);
        f.say(0, format!("{:.0} m of land across the screen, so it is heard from {:.0} m off", W as f64 / scale as f64 * 0.03536, (up as f64 * 0.1).max(1.0)));
        for (k, intent) in [(0, Intent::Ask), (1, Intent::Tell)] {
            let b = s.bodies.list.iter().find(|b| b.id == ids[k]).unwrap().clone();
            let (to, tick) = (Some(ids[1 - k]), s.sim.world.tick);
            s.creatures.say(&b, &Utterance::new(ids[k], to, tick, Meaning::of(intent, Topic::Water), Manner { warmth: 300, ..Manner::plain(60) }), tick);
            f.say(1, format!("{} {}", if k == 0 { "She" } else { "He" }, Meaning::of(intent, Topic::Water).plain()));
            let mut loud = 0.0f64;
            for t in 0..36 {
                let (ev, h) = s.step([64, 64, 23 + up]);
                loud = loud.max(level(&h, |h| h.kind == Kind::Voice && h.cause.is_some_and(|c| c.act == Act::Speaks)));
                if t % 4 == 0 { f.say(2, format!("The voice: up to {loud:.0} dB here")) }
                let px = s.picture(&mut f, &Camera { centre: [64, 64, 13], scale });
                f.tick(&ev, &h, &px);
            }
        }
    }
    s.end();
    f.end(false);
}

/// mind-lab's Bryn meets a boar where none was looked for, and cries for help.
fn cry(out: &str) {
    use fv_mind_lab::danger::runs::*;
    use fv_mind_lab::people::scenarios::BRYN;
    let c = Case { seed: 1, temper: TEMPERS[1].1, allies: true, expected: false };
    let (mut v, _) = build_cast(&c, &Cast { to_allies: 700, from_allies: 700, ally_dist: 16, calls: 700, others: TEMPERS[1].1, others_hunt: false });
    meet(&mut v, 1, 8);
    let mut f = Film::new(out, "cry-for-help");
    f.title("A boar comes at Bryn, whose mind chooses to cry for help");
    f.note("Bryn's mind and the boar are mind-lab's danger test; the boar has no body here to draw.");
    f.note("Bryn was given a body by hand; it goes where the mind goes, a metre there a metre here.");
    let (nx, ny) = (160usize, 128usize);
    let mut s = Stage::new(&mut f, field(Lie::Grass, nx, ny).0);
    let start = [v.w.people[BRYN].x, v.w.people[BRYN].y];
    let id = s.bodies.place(nx as i64 / 2, ny as i64 / 2, 7, Build::WOMAN, &s.sim.world);
    s.creatures.sense(&s.sim, &s.bodies.list);
    for _ in 0..10 { s.step([80, 64, 20]); }
    let mut cries = 0;
    for second in 0..12 {
        v.run(1);
        let (p, q) = (&v.w.people[BRYN], &v.w.boars[0]);
        let d = (((p.x - q.x).pow(2) + (p.y - q.y).pow(2)) as f64).sqrt();
        let to = [(nx as i64 / 2 + (p.x - start[0]) as i64 * 10).clamp(4, nx as i64 - 5), (ny as i64 / 2 + (p.y - start[1]) as i64 * 10).clamp(4, ny as i64 - 5)];
        let at = s.at(id);
        if (at[0] as i64 - to[0]).abs() + (at[1] as i64 - to[1]).abs() > 3 { s.bodies.act(id, Does::WalkTo { goal: [to[0] * CELL + CELL / 2, to[1] * CELL + CELL / 2], speed: mm_s(3_000) }, &mut s.sim); }
        let why = v.folk[BRYN].m.held.response.map_or("none", |r| rname(Some(r)));
        f.say(0, format!("Second {second} of the mind's world: the boar is {d:.0} m off. Bryn's mind: {why}"));
        if v.w.air.iter().any(|u| u.speaker == BRYN && u.say == fv_mind_lab::people::talk::Say::Help) {
            let b = s.bodies.list[0].clone();
            cries += 1;
            // (As loud as a cry is there: 80 dB at 1 m.)
            let db = fv_mind_lab::people::sound::voice_db(fv_mind_lab::people::sound::SHOUT) / 10;
            let tick = s.sim.world.tick;
            let m = v.folk[BRYN].m.mods;
            let how = Manner { db, breathless: s.creatures.breathless(id), warmth: 0, mood: m.mood, stirred: m.arousal.max(m.stress) - m.fatigue / 2 };
            s.creatures.say(&b, &Utterance::new(id, None, tick, Meaning::of(Intent::CallForHelp, Topic::Nothing), how), tick);
            f.say(3, say_manner(&how));
            f.say(1, format!("Tick {tick}: Bryn calls for help, {db} dB at 1 m (call {cries})"));
        }
        for _ in 0..20 {
            let at = s.at(id);
            let (ev, h) = s.step([at[0], at[1] - 40, at[2] + 14]);
            let b = s.bodies.list[0].clone();
            say_voice(&mut f, 2, &b, "her", &ev);
            let px = s.picture(&mut f, &Camera { centre: [at[0], at[1], 10], scale: 8 });
            f.tick(&ev, &h, &px);
        }
    }
    assert!(cries > 0, "nobody cried");
    s.end();
    f.end(false);
}

/// One person's breath standing at rest, running, and after a minute's run.
fn breathing(out: &str) {
    let mut f = Film::new(out, "breathing");
    f.note("He was placed and sent running by hand; how much he breathes goes by what his body burns.");
    let mut s = Stage::new(&mut f, field(Lie::Soil(150), 224, 32).0);
    let id = s.bodies.place(112, 16, 6, Build::MAN, &s.sim.world);
    s.creatures.sense(&s.sim, &s.bodies.list);
    for _ in 0..40 { s.step([112, 11, 20]); }
    let show = |s: &mut Stage, f: &mut Film, ticks: u32, title: &str| {
        f.title(title);
        let (mut breaths, mut loud) = (0, 0.0f64);
        for k in 0..ticks {
            let at = s.at(id);
            let (ev, h) = s.step([at[0], at[1] - 10, at[2] + 15]);
            let b = s.bodies.list[0].clone();
            let _ = &mut breaths;
            f.say(0, format!("He needs {:.0} litres of air a minute for what he burns", s.creatures.air(id)));
            if k % 2 == 0 { say_voice(f, 1, &b, "his", &ev) }
            loud = loud.max(level(&h, |h| h.kind == Kind::Voice));
            if k % 5 == 0 { f.say(2, format!("His breath now {:.0} dB at the listener, 1 m off; loudest here {loud:.0} dB", level(&h, |h| h.kind == Kind::Voice))) }
            let px = s.picture(f, &Camera { centre: [at[0].clamp(20, 204), 16, 13], scale: 14 });
            f.tick(&ev, &h, &px);
        }
    };
    show(&mut s, &mut f, 100, "At rest");
    f.part(true);
    show(&mut s, &mut f, 100, "At rest, louder");
    f.part(false);
    // Up and down for a minute.
    let mut to = 210;
    for k in 0..1_200 {
        if s.bodies.list[0].mode == Mode::Stand { s.bodies.act(id, Does::WalkTo { goal: [to * CELL, 16 * CELL + CELL / 2], speed: mm_s(3_500) }, &mut s.sim); to = 224 - to }
        if k == 1_130 { break }
        s.step([112, 11, 20]);
    }
    show(&mut s, &mut f, 60, "Near the end of a minute's run at 3.5 m/s");
    s.bodies.act(id, Does::Stand, &mut s.sim);
    show(&mut s, &mut f, 160, "Standing after the run");
    s.end();
    f.end(false);
}

/// What nobody in the simulation has a cause to do yet: written by hand.
fn by_hand(out: &str) {
    use fv_sound::voice::by_hand::*;
    let mut f = Film::new(out, "test-by-hand");
    f.note("Nobody in the valley coughs, sneezes or snores: nothing gives them cause to yet.");
    for (build, who) in [(Build::MAN, "A man of 65 kg"), (Build::child(true, 6), "A girl of six")] {
        for (act, what) in [(ByHand::Cough, "coughs"), (ByHand::Sneeze, "sneezes"), (ByHand::Snore, "snores")] {
            let mut s = Stage::new(&mut f, path(Lie::Soil(150)).0);
            let id = s.bodies.place(48, 16, 6, build, &s.sim.world);
            s.creatures.sense(&s.sim, &s.bodies.list);
            if act == ByHand::Snore { s.bodies.act(id, Does::Posture(fv_body::wild::Posture::Lie), &mut s.sim); }
            for _ in 0..if act == ByHand::Snore { 80 } else { 6 } { s.step([48, 6, 20]); }
            f.title(&format!("test, by hand: {who} {what}"));
            for r in 0..4 { f.say(r, "") }
            let b = s.bodies.list[0].clone();
            let a = fv_sound::creatures::airway(&b);
            let holds = match act { ByHand::Cough => cough(&a), ByHand::Sneeze => sneeze(&a), ByHand::Snore => snore(&a) };
            let long = holds.len() as u32 / 5;
            f.say(0, "test: acts written by hand, not chosen by anyone");
            let tick = s.sim.world.tick;
            s.creatures.voice(&b, Act::ByHand(act), holds, tick, tick);
            let mut loud = 0.0f64;
            for _ in 0..long + 16 {
                let at = s.at(id);
                let (ev, h) = s.step([at[0], at[1] - 10, at[2] + 14]);
                say_voice(&mut f, 1, &b, if matches!(b.build.who, Who::Woman { .. }) { "her" } else { "his" }, &ev);
                loud = loud.max(level(&h, |h| h.kind == Kind::Voice));
                f.say(2, format!("Now {:.0} dB, loudest {loud:.0} dB, at the listener 1 m off", level(&h, |h| h.kind == Kind::Voice)));
                let px = s.picture(&mut f, &Camera { centre: [48, 16, if act == ByHand::Snore { 7 } else { 12 }], scale: 13 });
                f.tick(&ev, &h, &px);
            }
            s.end();
        }
    }
    f.end(false);
}
