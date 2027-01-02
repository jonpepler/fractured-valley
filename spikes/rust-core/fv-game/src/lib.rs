//! The whole game, one tick at a time: the world and everything living in it, in a crate that
//! knows nothing of a browser, a clock on the wall or a picture.
//!
//! [`Game`] alone knows the order of a tick ([`Game::tick`]). The page's `Sandbox` (fv-wasm), the
//! soak's runs, films and the animals' tests each keep one of these instead of calling the parts
//! in an order of their own.
//!
//! The parts are build switches (`bodies`, `rot`, `plants`, `lives`), as fv-wasm's are: a save
//! holds which its build had.

#[cfg(feature = "plants")]
pub mod snow;
pub mod save;
pub mod valley;

use fv_core::sim::{Command, Scheduled, Sim};

/// What came of a body's act in a tick: whose, and what.
#[cfg(feature = "bodies")]
pub type Came = (u64, fv_body::body::Outcome);
#[cfg(not(feature = "bodies"))]
pub type Came = (u64, ());

/// Called after each tick a skip ahead runs first, for whoever follows the world tick by tick (the
/// page's sound and speech).
pub type Each<'a> = &'a mut dyn FnMut(&Game);

/// A world and everything living in it. Nothing outside reaches
/// in: an edit goes through it, and what it holds is there to read.
pub struct Game {
    sim: Sim,
    /// The generated valley it is, if it is one.
    place: Option<valley::Place>,
    /// In the valley, edits waiting for their ground to be refined: sent again then.
    waiting: Vec<Command>,
    /// The next sequence number for a command on tick `seq_tick`.
    seq: u32,
    seq_tick: u64,
    edits: u64,
    /// Goes up whenever the plants look different: whoever draws them looks again.
    looks: u64,
    /// People and animals, once one is placed; stepped after every tick.
    #[cfg(feature = "bodies")]
    bodies: Option<fv_body::Bodies>,
    /// Minds living in some of those bodies (WO35), while there are any;
    /// stepped at the end of every tick.
    #[cfg(feature = "lives")]
    lives: Option<fv_lives::Lives>,
    /// The person placed last: the one "walk here" sends.
    #[cfg(feature = "bodies")]
    last_body: Option<u64>,
    /// In the valley, people whose deaths wait for the ground under them
    /// to be refined to 10 cm (`body_dies`), and the ticks each has waited.
    #[cfg(all(feature = "bodies", feature = "rot"))]
    dying: Vec<(u64, u32)>,
    /// Rot and mould (WO22), from the first skip ahead; stepped after every
    /// tick. With the edit count it last took in new dead matter at.
    #[cfg(feature = "rot")]
    rot: Option<(fv_rot::Rot, u64)>,
    /// In the valley, cells a tool's edit wrote (and the cell under each),
    /// for rot to take once their brick is at 10 cm and the edit has landed
    /// (a scan of the whole valley per edit would cost a quarter second).
    #[cfg(feature = "rot")]
    rot_edits: Vec<[usize; 3]>,
    /// Plants (WO25), from the first tree planted or day grown.
    #[cfg(feature = "plants")]
    flora: Option<fv_plants::flora::Flora>,
    /// The edit count the flora's columns were last fitted to.
    #[cfg(feature = "plants")]
    flora_edits: u64,
    /// In the valley, plantings waiting for their ground to be refined
    /// (cell x, y, species, ticks waited): tried again after each tick.
    #[cfg(feature = "plants")]
    planting: Vec<(usize, usize, u8, u32)>,
    /// The live soil matter last handed to rot (roots, reserves, seeds),
    /// by cell: rot leaves it alone.
    #[cfg(all(feature = "plants", feature = "rot"))]
    live_last: std::collections::BTreeMap<[usize; 3], i64>,
    /// The next day of the plants' calendar whose weather rot hasn't had yet.
    #[cfg(all(feature = "plants", feature = "rot"))]
    rain_day: u64,
    /// How far lying snow has got, while it is on ([`Game::lie_snow`]).
    #[cfg(feature = "plants")]
    snow: Option<snow::Clock>,
}

/// What [`Game::for_tests`] opens.
#[doc(hidden)]
pub struct Parts<'a> {
    pub sim: &'a mut Sim,
    #[cfg(feature = "bodies")]
    pub bodies: &'a mut Option<fv_body::Bodies>,
    #[cfg(feature = "lives")]
    pub lives: &'a mut Option<fv_lives::Lives>,
    #[cfg(feature = "plants")]
    pub flora: &'a mut Option<fv_plants::flora::Flora>,
}

impl Game {
    /// A game in any world: a box, a film's window.
    pub fn new(sim: Sim) -> Game {
        let seq_tick = sim.world.tick;
        Game { sim, place: None, waiting: Vec::new(), seq: 0, seq_tick, edits: 0, looks: 0, #[cfg(feature = "bodies")] bodies: None, #[cfg(feature = "lives")] lives: None, #[cfg(feature = "bodies")] last_body: None, #[cfg(all(feature = "bodies", feature = "rot"))] dying: Vec::new(), #[cfg(feature = "rot")] rot: None, #[cfg(feature = "rot")] rot_edits: Vec::new(), #[cfg(feature = "plants")] flora: None, #[cfg(feature = "plants")] flora_edits: 0, #[cfg(feature = "plants")] planting: Vec::new(), #[cfg(all(feature = "plants", feature = "rot"))] live_last: Default::default(), #[cfg(all(feature = "plants", feature = "rot"))] rain_day: 0, #[cfg(feature = "plants")] snow: None }
    }

    /// The generated valley, `metres` across, in a season `dryness` per mille dry ([`valley::make`]).
    pub fn valley(metres: u32, seed: u64, dryness: i64) -> Game {
        let (sim, place) = valley::make(metres, seed, dryness);
        Game { place: Some(place), ..Game::new(sim) }
    }

    /// One tick of everything, and what came of the bodies' acts in it.
    pub fn tick(&mut self) -> Vec<Came> {
        self.release();
        self.tick_once()
    }

    pub fn sim(&self) -> &Sim { &self.sim }
    #[cfg(feature = "bodies")]
    pub fn bodies(&self) -> Option<&fv_body::Bodies> { self.bodies.as_ref() }
    #[cfg(feature = "lives")]
    pub fn lives(&self) -> Option<&fv_lives::Lives> { self.lives.as_ref() }
    #[cfg(feature = "rot")]
    pub fn rot(&self) -> Option<&fv_rot::Rot> { self.rot.as_ref().map(|r| &r.0) }
    #[cfg(feature = "plants")]
    pub fn flora(&self) -> Option<&fv_plants::flora::Flora> { self.flora.as_ref() }
    /// The day of the plants' calendar rot's weather has reached.
    #[cfg(all(feature = "plants", feature = "rot"))]
    pub fn rain_day(&self) -> u64 { self.rain_day }
    /// How many edits it has had: tools' and its own.
    pub fn edits(&self) -> u64 { self.edits }
    /// Goes up whenever the plants look different: whoever draws them looks again then.
    pub fn looks(&self) -> u64 { self.looks }

    /// The mean wind it sits in, mm/s along x and y.
    pub fn set_wind(&mut self, x: i64, y: i64) { self.sim.flow.wind_mean = [x, y] }
    /// Brings everything still owed to this tick in, before it is read or changed between ticks.
    pub fn sync(&mut self) { self.sim.sync() }

    /// Keeps what a tick made that can be heard (the flames, the rain, what broke), or no longer.
    /// Nothing in the world reads it (`fv_sound::Ears::listen`).
    #[cfg(feature = "sound")]
    pub fn listen(&mut self, on: bool) { if on { fv_sound::Ears::listen(&mut self.sim) } else { fv_sound::Ears::unlisten(&mut self.sim) } }

    /// The one way past the tick and its order: everything in the game, to write to. For setting
    /// up a test, a probe or a film between ticks; never in the game.
    #[doc(hidden)]
    pub fn for_tests(&mut self) -> Parts<'_> {
        Parts {
            sim: &mut self.sim,
            #[cfg(feature = "bodies")]
            bodies: &mut self.bodies,
            #[cfg(feature = "lives")]
            lives: &mut self.lives,
            #[cfg(feature = "plants")]
            flora: &mut self.flora,
        }
    }

    /// The generated valley it is, if it is one.
    pub fn place(&self) -> Option<&valley::Place> { self.place.as_ref() }

    /// Edits waiting for their ground to be refined.
    pub fn waiting(&self) -> &[Command] { &self.waiting }

    pub fn inside(&self, x: i32, y: i32, z: i32) -> bool {
        let w = &self.sim.world;
        x >= 0 && y >= 0 && z >= 0 && (x as usize) < w.nx && (y as usize) < w.ny && (z as usize) < w.nz
    }

    /// A tool's edit: on the valley, a `Put` aimed at a brick that isn't at
    /// 10 cm is sent now (fv-core refuses it and refines the brick) and
    /// held, to be sent again once the brick is refined.
    pub fn edit(&mut self, command: Command) {
        if let (Some(_), Command::Put { x, y, z, .. }) = (self.place.as_ref(), command) {
            if !valley::fine(&self.sim, valley::key_of(x, y, z)) { self.waiting.push(command) }
        }
        self.schedule(command)
    }

    /// Held edits whose bricks are refined now go in this tick.
    fn release(&mut self) {
        if self.place.is_none() { return }
        let (ready, wait): (Vec<Command>, Vec<Command>) = self.waiting.drain(..).partition(|c| { let (x, y, z) = c.at(); valley::fine(&self.sim, valley::key_of(x, y, z)) });
        self.waiting = wait;
        for c in ready { self.schedule(c) }
    }

    pub fn schedule(&mut self, command: Command) {
        #[cfg(feature = "rot")]
        // (Before rot starts, its first scan takes what's there.)
        if let (Some(_), Some(_), Command::Put { x, y, z, .. }) = (self.place.as_ref(), self.rot.as_ref(), command) {
            let at = [x as usize, y as usize, z as usize];
            self.rot_edits.push(at);
            if at[2] > 0 { self.rot_edits.push([at[0], at[1], at[2] - 1]) }
        }
        let tick = self.sim.world.tick;
        if tick != self.seq_tick { self.seq_tick = tick; self.seq = 0 }
        self.sim.schedule(Scheduled { tick, peer: 0, seq: self.seq, command });
        self.seq += 1;
        self.edits += 1;
    }

    /// One tick of the world, and of the people in it (their loads on the
    /// ground before it, their own step after it).
    fn tick_once(&mut self) -> Vec<Came> {
        // The people and rot stand in for physics: their writes between
        // ticks don't count as edits, so the steady light keeps its cadence
        // (a user's edit since the last tick still does).
        #[cfg(feature = "bodies")]
        if let Some(b) = self.bodies.as_mut() {
            let edited = self.sim.steady_stale();
            // Branches too thin for whoever is on them give way.
            #[cfg(feature = "plants")]
            if let Some(f) = self.flora.as_ref() {
                if b.snap_branches(&mut self.sim, |w, on| f.breaks(w, on)) > 0 { self.looks += 1 }
            }
            b.write_loads(&mut self.sim.world);
            if !edited { self.sim.writes_are_physics() }
        }
        self.sim.step();
        #[allow(unused_mut)]
        let mut done: Vec<Came> = Vec::new();
        #[cfg(feature = "bodies")]
        if let Some(b) = self.bodies.as_mut() {
            // What living twigs bear, for whoever is about to tread or perch on one.
            #[cfg(feature = "plants")]
            if let Some(f) = self.flora.as_ref() {
                let edited = self.sim.steady_stale();
                b.feel_twigs(&mut self.sim, |w, cells| f.bears(w, cells).into_iter().map(|b| b.map(|b| b.load_mn)).collect());
                if !edited { self.sim.writes_are_physics() }
            }
            done = b.step(&mut self.sim);
            // Whoever has come down, dying, lies as flesh next (below).
            #[cfg(feature = "rot")]
            self.dying.extend(done.iter().filter(|o| o.1 == fv_body::body::Outcome::Collapsed).map(|o| (o.0, 0)));
        }
        #[cfg(feature = "rot")]
        if let Some((r, seen)) = self.rot.as_mut() {
            // (Blood first: ground taken on after it would count it as its own.)
            #[cfg(feature = "bodies")]
            if let Some(b) = self.bodies.as_mut() { take_blood(b, r, &self.sim) }
            // Dead matter placed since (an edit lands on the tick after it's
            // made): start rotting it too.
            // (Not in the valley: a scan of every cell there costs a
            // quarter of a second; its ground was taken when rot started.)
            if *seen != self.edits { if self.place.is_none() { adopt_new(r, &self.sim) } *seen = self.edits }
            if self.place.is_some() && !self.rot_edits.is_empty() {
                let sim = &self.sim;
                #[cfg(feature = "plants")]
                let before = r.patches.len();
                self.rot_edits.retain(|&at| {
                    if !valley::fine(sim, valley::key_of(at[0] as u16, at[1] as u16, at[2] as u16)) { return true }
                    if !r.patches.contains_key(&at) && fv_rot::Rot::dead_for_sure(sim, at) { r.adopt(sim, at); }
                    false
                });
                // Adopting takes the ground round what was put, which may
                // hold live roots: label them before rot steps.
                #[cfg(feature = "plants")]
                if r.patches.len() > before { if let Some(f) = self.flora.as_ref() { hand_over_live(f, r, sim, &mut self.live_last) } }
            }
            #[cfg(feature = "bodies")]
            if let Some(b) = self.bodies.as_mut() { take_urine(b, r, &mut self.sim) }
            r.after_tick(&mut self.sim);
        }
        #[cfg(all(feature = "bodies", feature = "rot"))]
        let laid = !self.dying.is_empty() && self.finish_dying();
        #[cfg(not(all(feature = "bodies", feature = "rot")))]
        let laid = false;
        #[cfg(feature = "plants")]
        if !self.planting.is_empty() { self.finish_planting() }
        // Last, when whoever died this tick has gone: the minds see the
        // tick's end and tell their bodies what to do in the next.
        #[cfg(feature = "lives")]
        if self.lives.is_some() {
            self.bury();
            if let (Some(l), Some(b)) = (self.lives.as_mut(), self.bodies.as_mut()) { l.step(&mut self.sim, b, &done) }
        }
        // (But a body laid down counts as an edit, as a stone put there does:
        // the steady light is traced afresh for it, or it would come up out
        // of the dark a quarter at a time over four ticks.)
        if !laid { self.sim.writes_are_physics() }
        #[cfg(feature = "plants")]
        self.snow_tick();
        done
    }

    /// Minds whose bodies have gone go too; with the last of them the
    /// sandbox is as if there had been none.
    #[cfg(feature = "lives")]
    fn bury(&mut self) {
        let (Some(l), Some(b)) = (self.lives.as_mut(), self.bodies.as_mut()) else { return };
        l.bury(b);
        if l.list.is_empty() { self.lives = None; b.day = Default::default() }
    }

    /// Start the flora if need be, and fit its columns again to the
    /// ground if the world was edited since (a mound, a dug hole).
    #[cfg(feature = "plants")]
    pub fn ready_flora(&mut self) {
        let edits = self.edits;
        if self.flora.is_none() {
            let mut f = new_flora(&self.sim);
            // The valley's refined ground has many grass cells, and light is
            // what costs (a season after a fire: 5.1 s native at 7 days, 0.5 s
            // at 30, 16 m): measured monthly there, as WO25 advises.
            if self.place.is_some() { f.light_every = 30 }
            self.flora = Some(f);
            self.flora_edits = edits
        }
        if self.flora_edits != edits { self.flora.as_mut().unwrap().refresh_columns(&self.sim); self.flora_edits = edits }
    }

    /// A seedling of `kind` (a species' name) on the ground column under
    /// cell (x, y). Its id + 1, or 0 when it can't grow there (no soil, or
    /// something in the way). In the valley, where its ground is still at
    /// 40 cm and the engine is mid-step, the planting waits for the next
    /// boundary (WO25's `plant_tree_why`, `NoPlant::Later`) and comes on a
    /// tick soon after: then this says `u32::MAX`. Between ticks, from a
    /// click.
    #[cfg(feature = "plants")]
    pub fn plant(&mut self, x: i32, y: i32, _z: i32, kind: &str) -> u32 {
        if x < 0 || y < 0 { return 0 }
        let Some(species) = fv_plants::species::SPECIES.iter().position(|s| s.name == kind) else { return 0 };
        match self.plant_now(x as usize, y as usize, species as u8) {
            Ok(k) => k as u32 + 1,
            Err(fv_plants::flora::NoPlant::Later) => { self.planting.push((x as usize, y as usize, species as u8, 0)); u32::MAX }
            Err(_) => 0,
        }
    }

    #[cfg(feature = "plants")]
    fn plant_now(&mut self, x: usize, y: usize, species: u8) -> Result<usize, fv_plants::flora::NoPlant> {
        self.ready_flora();
        let flora = self.flora.as_mut().unwrap();
        let k = flora.plant_tree_why(&mut self.sim, x, y, species)?;
        self.looks += 1;
        self.edits += 1;
        Ok(k)
    }

    /// Valley plantings waiting for their ground: tried after each tick;
    /// dropped once planted or refused for good, or after 64 ticks.
    #[cfg(feature = "plants")]
    fn finish_planting(&mut self) {
        for (x, y, sp, waited) in core::mem::take(&mut self.planting) {
            if let Err(fv_plants::flora::NoPlant::Later) = self.plant_now(x, y, sp) {
                if waited < 64 { self.planting.push((x, y, sp, waited + 1)) }
            }
        }
    }

    /// Grow the plants `days` days on the slow clock (the fine physics held):
    /// grass and trees take up light, water and air, all booked. Starts
    /// the flora on the first call. With rot on, rot owns decay, and dead
    /// wood the plants let go of starts rotting. In the valley the trees'
    /// ground is first brought back to 10 cm (WO25's `hold_ground`), which
    /// the engine does only between coarse steps: the world runs a tick or
    /// two for that if need be. Grass on 40 cm ground waits (not yet).
    #[cfg(feature = "plants")]
    #[allow(unused_variables)]
    pub fn grow_days(&mut self, days: u32, each: Each) -> bool {
        if days == 0 { return false }
        #[cfg(all(feature = "bodies", feature = "rot"))]
        self.land(each);
        self.sim.sync();
        self.ready_flora();
        if self.place.is_some() {
            let mut ticks = 0;
            while self.flora.as_ref().unwrap().hold_ground(&mut self.sim) == fv_plants::ground::Ground::Later {
                if ticks == 64 { return false }
                self.release();
                self.tick_once();
                each(self);
                ticks += 1;
            }
            // Edits held for those bricks may have landed in the ticks.
            self.ready_flora();
        }
        // Lying snow keeps each day's rain and snow till it melts.
        let from = self.flora.as_ref().unwrap().day;
        let water: Vec<Option<i64>> = if self.snow.is_some() { (from..from + days as u64).map(|d| self.snow_day(d)).collect() } else { Vec::new() };
        let flora = self.flora.as_mut().unwrap();
        #[cfg(feature = "rot")]
        match self.rot.as_mut() {
            Some((r, _)) => flora.grow_days_watered_with(&mut self.sim, days, &water, r),
            None => { flora.rot_on = false; flora.grow_days_watered(&mut self.sim, days, &water) }
        }
        #[cfg(not(feature = "rot"))]
        flora.grow_days_watered(&mut self.sim, days, &water);
        // Straight after the plants move matter (before rot's next step):
        // tell rot which soil matter is alive, and hand it the dead wood.
        #[cfg(feature = "rot")]
        if let Some((r, _)) = self.rot.as_mut() {
            // Dead wood first: adopting it takes the ground round it, which
            // may hold live roots, and the labelling then covers those too.
            for at in flora.dead_wood_cells(&self.sim) { if !r.patches.contains_key(&at) { r.adopt(&self.sim, at); } }
            hand_over_live(flora, r, &self.sim, &mut self.live_last);
            r.set_covered(flora.covered_columns(&self.sim));
        }
        self.looks += 1;
        self.edits += 1;
        true
    }

    #[cfg(feature = "rot")]
    #[allow(unused_variables)]
    pub fn advance_rot(&mut self, seconds: f64, each: Each) -> bool {
        if !(seconds > 0.0) { return false }
        #[cfg(feature = "bodies")]
        self.land(each);
        self.sim.sync();
        // The plants' calendar gives the rain, so it starts with rot, and
        // the two count their days from the same one.
        #[cfg(feature = "plants")]
        self.ready_flora();
        let edits = self.edits;
        let valley = self.place.is_some();
        let (r, seen) = self.rot.get_or_insert_with(|| (fv_rot::Rot::new(), u64::MAX));
        // Blood from before rot started has waited for it. (Before it takes on the
        // ground, blood and all.)
        #[cfg(feature = "bodies")]
        if let Some(b) = self.bodies.as_mut() { take_blood(b, r, &self.sim) }
        take_dead(r, seen, edits, valley, &self.sim);
        *seen = edits;
        // Urine from before rot started has waited for it.
        #[cfg(feature = "bodies")]
        if let Some(b) = self.bodies.as_mut() { take_urine(b, r, &mut self.sim) }
        // In the valley `advance` first takes ground laid bare (burnt, dug);
        // take it here instead, so the labelling below covers it too.
        if valley { r.adopt_laid_bare(&self.sim); }
        // The plants' live soil matter is never rotted.
        #[cfg(feature = "plants")]
        if let Some(f) = self.flora.as_ref() { hand_over_live(f, r, &self.sim, &mut self.live_last) }
        let ms = (seconds * 1000.0) as i64;
        // The plants' weather, day by day: the ground comes to each day's
        // temperature (not in the valley yet), and its rain falls on what
        // lies there (WO25's
        // columns leave it to rot there; the rest of the ground gets the same
        // days' rain when the plants grow through them). The page skips rot,
        // then plants, so rot reads on from its own last day, and never lags
        // behind the plants'.
        #[cfg(feature = "plants")]
        if let Some(f) = self.flora.as_ref() {
            self.rain_day = self.rain_day.max(f.day);
            while self.rot.as_ref().is_some_and(|r| r.0.days_last() < ms) {
                // (Lying snow keeps the day's rain and snow till it melts.)
                let water = self.snow_day(self.rain_day);
                let (Some(f), Some((r, _))) = (self.flora.as_ref(), self.rot.as_mut()) else { break };
                let mut d = f.weather_on_day(self.rain_day);
                if let Some(um) = water { (d.rain_um, d.snow_um) = (um, 0) }
                r.weather_ahead([d]);
                self.rain_day += 1;
            }
        }
        if let Some((r, _)) = self.rot.as_mut() { r.advance(&mut self.sim, ms) }
        self.edits += 1;
        true
    }

    /// A person (WO24's fv-body) standing on the ground under cell
    /// (x, y, z). Returns its id. Between ticks, from a click: deterministic
    /// for one player (a queued command for peers later).
    #[cfg(feature = "bodies")]
    pub fn place_body(&mut self, x: i32, y: i32, z: i32, _plan: &str) -> u32 {
        self.sim.sync();
        let b = self.bodies.get_or_insert_with(fv_body::Bodies::default);
        // The valley's adults, a woman and a man by turns.
        let who = fv_body::body::Build::villager(b.list.len() % 2 == 0, 30);
        let id = b.place(x as i64, y as i64, z as i64, who, &self.sim.world);
        self.last_body = Some(id);
        self.edits += 1;
        id as u32
    }

    /// A body of `build` on the ground under cell (x, y, z), put in
    /// `posture` if given (a deer bedded, a person sitting). Its id.
    #[cfg(feature = "bodies")]
    pub fn place_build(&mut self, x: i64, y: i64, z: i64, build: fv_body::body::Build, posture: Option<fv_body::wild::Posture>) -> u64 {
        self.sim.sync();
        let b = self.bodies.get_or_insert_with(fv_body::Bodies::default);
        let id = b.place(x, y, z, build, &self.sim.world);
        if let Some(p) = posture { b.act(id, fv_body::Act::Posture(p), &mut self.sim); }
        self.last_body = Some(id);
        self.edits += 1;
        id
    }

    /// A grown roe deer (a doe) standing on the ground under cell
    /// (x, y, z), living by her own mind (WO35's fv-lives), founded from
    /// `seed`. The world has no calendar: the first one placed says what day
    /// of the year it is (0 to 364) and what second of the day; for the
    /// rest those are not used. Returns her id. Between ticks, as
    /// [`Game::place_body`].
    #[cfg(feature = "lives")]
    pub fn place_roe(&mut self, x: i32, y: i32, z: i32, seed: u32, day_of_year: u32, second_of_day: u32) -> u32 {
        self.sim.sync();
        let t = self.sim.world.tick;
        let b = self.bodies.get_or_insert_with(fv_body::Bodies::default);
        let id = b.place(x as i64, y as i64, z as i64, fv_body::body::Build::DEER, &self.sim.world);
        let l = self.lives.get_or_insert_with(|| fv_lives::Lives::new(&self.sim.world, fv_lives::Date::told(t, day_of_year, second_of_day)));
        let roe = fv_lives::roe::Roe::new(id, seed as u64, &l.grass);
        l.list.push(roe);
        l.tell(t, b);
        self.edits += 1;
        id as u32
    }

    /// The page's "animal" tool: an animal of `kind` (from
    /// `Sandbox::living_kinds`) living by its own mind, in a world where the first
    /// one comes at four in the afternoon on the 20th of June. 0 if this
    /// build has no such animal, or it can't be put there
    /// ([`Game::why_no_animal`]).
    #[cfg(feature = "lives")]
    pub fn place_animal(&mut self, x: i32, y: i32, z: i32, kind: &str) -> u32 {
        if !self.why_no_animal(x, y).is_empty() { return 0 }
        // (Each its own temper and its own luck, the same for the same clicks.)
        let seed = self.bodies.as_ref().map_or(1, |b| b.next_id.max(1)) as u32;
        if kind == "roe deer" { self.place_roe(x, y, z, seed, 170, 16 * 3_600) } else { 0 }
    }

    /// Why an animal can't be put at column (x, y), in words for the
    /// player, or nothing if it can. (In water that is over
    /// its legs there or within 3 m: none of them swims yet, and under a
    /// river's banks it would stand until it starved.)
    #[cfg(feature = "lives")]
    pub fn why_no_animal(&self, x: i32, y: i32) -> String {
        let w = &self.sim.world;
        if x < 0 || y < 0 || x as usize >= w.nx || y as usize >= w.ny { return "That is outside the world.".into() }
        let near = |d: i64| (x as i64 + d * 500_000 / fv_body::units::CELL, y as i64 + d * 500_000 / fv_body::units::CELL);
        let water = |x: i64, y: i64| if x < 0 || y < 0 || x >= w.nx as i64 || y >= w.ny as i64 { 0 } else { fv_lives::grass::water(w, x, y) };
        let deep = water(x as i64, y as i64) > 0 && (-6..=6).any(|dy| (-6..=6).any(|dx| water(near(dx).0, near(dy).1) > fv_body::body::Build::DEER.leg));
        if deep { "The water is too deep there: animals can't swim yet.".into() } else { String::new() }
    }

    /// Tells body `id` what to do, at once ([`fv_body::Bodies::act`]), and what came of it if
    /// that is known already. Refused if there is no such body.
    #[cfg(feature = "bodies")]
    pub fn act(&mut self, id: u64, act: fv_body::Act) -> Option<fv_body::body::Outcome> {
        let Some(b) = self.bodies.as_mut() else { return Some(fv_body::body::Outcome::Refused) };
        b.act(id, act, &mut self.sim)
    }

    /// Turns body `id` to face `to` (x, y; any length), at once: to put it down facing that way.
    #[cfg(feature = "bodies")]
    pub fn face(&mut self, id: u64, to: [i64; 2]) { if let Some(b) = self.bodies.as_mut().and_then(|b| b.get_mut(id)) { b.facing = to } }

    /// Send the person placed last walking (`run`: at a run) to cell (x, y).
    /// False if there's no one, or they can't now (lying, falling).
    #[cfg(feature = "bodies")]
    pub fn walk_to(&mut self, x: i32, y: i32, run: bool) -> bool {
        let (Some(id), Some(b)) = (self.last_body, self.bodies.as_mut()) else { return false };
        let c = fv_body::units::CELL;
        let goal = [x as i64 * c + c / 2, y as i64 * c + c / 2];
        let speed = fv_body::units::mm_s(if run { 3_000 } else { 1_400 });
        !matches!(b.act(id, fv_body::Act::WalkTo { goal, speed }, &mut self.sim), Some(fv_body::body::Outcome::Refused))
    }

    /// The person placed last dies: their muscles let go and they come down
    /// (WO24's `Bodies::collapse`, a second or two of ticks), and then their
    /// body lies as flesh where it came to rest (`Bodies::die`), its coat
    /// their clothes, and rot (WO22) takes it from there, on the ticks and
    /// on the skip-ahead button. Rot's local substances (`flesh`, `food`)
    /// join the end of the world's substance table on the first death;
    /// nothing else moves. In the valley the body lies only on ground held
    /// at 10 cm: where that is still at 40 cm, the bricks round them are
    /// refined first (the engine's `Levels::refine_at_boundary`), which
    /// takes a tick or two more. Several can die at once. False if there's
    /// no one left to. If there is no room for the flesh even at 10 cm they
    /// lie there undecayed, still drawn. Between ticks, from a button.
    #[cfg(all(feature = "bodies", feature = "rot"))]
    pub fn body_dies(&mut self) -> bool {
        let (Some(id), Some(b)) = (self.last_body, self.bodies.as_mut()) else { return false };
        self.sim.sync();
        let begun = b.collapse(id, &self.sim);
        // The next one asked is the one placed before.
        self.last_body = b.list.iter().rev().find(|b| b.id != id && !matches!(b.mode, fv_body::body::Mode::Collapse(_))).map(|b| b.id);
        begun
    }

    /// Asks the engine to refine the coarse bricks round body `id` (its
    /// soles' brick, the one under and the one above, two bricks either
    /// side; `Levels::refine_at_boundary`). `Some(true)`: refined now;
    /// `Some(false)`: nothing there to refine (or no such body); `None`: not
    /// at a coarse step's boundary, ask again after a tick.
    #[cfg(all(feature = "bodies", feature = "rot"))]
    fn refine_for(&mut self, id: u64) -> Option<bool> {
        let Some(pos) = self.bodies.as_ref().and_then(|b| b.list.iter().find(|b| b.id == id)).map(|b| b.pos) else { return Some(false) };
        let bb = fv_body::units::CELL * fv_core::world::B as i64;
        let k = pos.map(|c| c.div_euclid(bb) as i32);
        let w = &self.sim.world;
        let nb = [w.nx / fv_core::world::B, w.ny / fv_core::world::B, w.nz / fv_core::world::B].map(|n| n as i32);
        let fv_core::sim::Sim { levels, world, books, .. } = &mut self.sim;
        let lv = levels.as_mut()?;
        let mut keys = Vec::new();
        for dz in -1..=1 { for dy in -2..=2 { for dx in -2..=2 {
            let key = [k[0] + dx, k[1] + dy, k[2] + dz];
            if (0..3).all(|i| (0..nb[i]).contains(&key[i])) && lv.is_coarse_key(key) { keys.push(key) }
        }}}
        if keys.is_empty() { return Some(false) }
        if lv.refine_at_boundary(world, books, &keys) { Some(true) } else { None }
    }

    /// Before a skip ahead: whoever is dying comes down first and lies as
    /// flesh, so no one hangs in the air for a month: up to 370 ticks of the
    /// world first (18.5 s of its time), usually 20 to 40.
    #[cfg(all(feature = "bodies", feature = "rot"))]
    fn land(&mut self, each: Each) {
        // (The longest fall, and the longest wait for the valley's ground.)
        for _ in 0..fv_body::collapse::LONGEST + 70 {
            let falling = self.bodies.as_ref().is_some_and(|b| b.list.iter().any(|b| matches!(b.mode, fv_body::body::Mode::Collapse(_)) && !fv_body::collapse::down(b)));
            if !falling && self.dying.is_empty() { return }
            self.release();
            self.tick_once();
            each(self);
        }
    }

    /// Whoever has come down lies as flesh now. In the valley the ground may
    /// have to be refined for that first: asked again after each tick until
    /// a coarse step's boundary; given up after 64 ticks with none, or if
    /// there is no room even at 10 cm. Whether any was laid down.
    #[cfg(all(feature = "bodies", feature = "rot"))]
    fn finish_dying(&mut self) -> bool {
        let mut laid = false;
        for (id, waited) in core::mem::take(&mut self.dying) {
            let died = self.die_now(id);
            laid |= died.is_ok();
            if died != Err(fv_body::die::Refused::NoRoom) || self.place.is_none() { continue }
            match self.refine_for(id) {
                Some(true) => laid |= self.die_now(id).is_ok(),
                None if waited < 64 => self.dying.push((id, waited + 1)),
                _ => {}
            }
        }
        laid
    }

    /// Body `id` dies now (see `body_dies`), or the reason it can't.
    #[cfg(all(feature = "bodies", feature = "rot"))]
    fn die_now(&mut self, id: u64) -> Result<(), fv_body::die::Refused> {
        let Some(b) = self.bodies.as_mut() else { return Err(fv_body::die::Refused::NoBody) };
        // (The valley has them from the start: see `valley::make`.)
        fv_rot::subs::add_to_world(&mut self.sim.world);
        let d = b.die(id, &mut self.sim)?;
        let edits = self.edits;
        let valley = self.place.is_some();
        let (r, seen) = self.rot.get_or_insert_with(|| (fv_rot::Rot::new(), u64::MAX));
        // Blood lost before this has waited for rot, as in `advance_rot`. (Before it
        // takes on the ground, blood and all.)
        take_blood(b, r, &self.sim);
        take_dead(r, seen, edits, valley, &self.sim);
        let cell = |a: &[i64; 3]| [a[0] as usize, a[1] as usize, a[2] as usize];
        for (a, coat) in d.flesh.iter().zip(&d.coats) {
            let at = cell(a);
            r.adopt(&self.sim, at);
            r.set_coat(at, *coat);
        }
        // What their hands held, if it rots (adopt refuses what doesn't).
        for a in &d.dropped {
            let at = cell(a);
            if !r.patches.contains_key(&at) { r.adopt(&self.sim, at); }
        }
        // The plants' live soil matter is never rotted (as in advance_rot):
        // labelled after every adoption, which takes the ground round a body
        // too (roots in it).
        #[cfg(feature = "plants")]
        if let Some(f) = self.flora.as_ref() { hand_over_live(f, r, &self.sim, &mut self.live_last) }
        self.edits += 1;
        // The count from before this edit, as advance_rot keeps it, so the
        // next tick looks once more for dead matter commands left there.
        *seen = edits;
        Ok(())
    }
}

/// Rot takes the dead matter it doesn't have yet. In a box, every cell
/// that is surely dead, once per edit. In the valley, only when rot starts,
/// and only the ground's top layer (WO22's `adopt_surface`): the soil deeper
/// down is taken as steady, and a scan of the whole valley costs a quarter
/// of a second; later dead matter there is adopted where it's made: a
/// body's flesh at its death, a tool's edit on the tick after it lands
/// (`rot_edits`).
#[cfg(feature = "rot")]
fn take_dead(r: &mut fv_rot::Rot, seen: &u64, edits: u64, valley: bool, sim: &Sim) {
    if valley { if *seen == u64::MAX { r.adopt_surface(sim); } }
    else if *seen != edits { adopt_new(r, sim) }
}

/// Tells rot of the blood that has gone into the ground since the last time, so it
/// rots as blood and not as old grass. (Where nothing rots, on stone, there is
/// nothing to tell.)
#[cfg(all(feature = "bodies", feature = "rot"))]
fn take_blood(bodies: &mut fv_body::Bodies, r: &mut fv_rot::Rot, sim: &Sim) {
    for b in std::mem::take(&mut bodies.bloodied) { if b.volatile > 0 { r.add_soft(sim, b.at.map(|v| v as usize), b.volatile); } }
}

/// Hands rot the urine people and animals have let go since the last time:
/// its urea feeds the soil it went into. What rot can't take now (soil too
/// dry) stays in the list, which is saved, and is offered
/// again next time.
#[cfg(all(feature = "bodies", feature = "rot"))]
fn take_urine(bodies: &mut fv_body::Bodies, r: &mut fv_rot::Rot, sim: &mut Sim) {
    bodies.wetted.retain(|u| u.urea > 0 && r.add_urea(sim, u.at.map(|v| v as usize), u.urea).is_none());
}

/// Start rotting the dead matter rot doesn't track yet (as
/// `Rot::adopt_all`, without restarting what's already rotting).
#[cfg(feature = "rot")]
fn adopt_new(r: &mut fv_rot::Rot, sim: &Sim) {
    let w = &sim.world;
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
        let at = [x, y, z];
        if !r.patches.contains_key(&at) && fv_rot::Rot::dead_for_sure(sim, at) { r.adopt(sim, at); }
    }}}
}

/// The sandbox's flora: seeded from the world, starting in spring (day 100).
/// On real weather: it begins on 11 April 1962, and that first winter is the
/// hard one of 1962-63. Set for play-testing (WO25's advice): light is
/// measured for fewer ticks, so a skipped season takes seconds.
#[cfg(feature = "plants")]
fn new_flora(sim: &Sim) -> fv_plants::flora::Flora {
    let mut f = fv_plants::flora::Flora::new(sim, sim.world.seed, 100);
    f.climate = fv_plants::calendar::Climate::lyneham();
    f.light_ticks = 4;
    f
}

/// Tells rot the plants' live matter (`Rot::set_live`): roots, reserves
/// and seed in the soil, and the live share of each grass cell; 0 for cells
/// live last time and not now (dead roots and grass become litter). As
/// fv-rot's own plants test hands it over.
#[cfg(all(feature = "plants", feature = "rot"))]
fn hand_over_live(flora: &fv_plants::flora::Flora, rot: &mut fv_rot::Rot, sim: &Sim, last: &mut std::collections::BTreeMap<[usize; 3], i64>) {
    // The live tissue's volatile part, exact for each tissue (WO25's
    // figures, b356f5c), which is what rot holds as live.
    let mut now: std::collections::BTreeMap<_, _> = flora.live_soil_volatile(sim).into_iter().collect();
    // Standing grass too (WO22, e73e637): rot keeps its live share and
    // rots the dead rest; a grass cell no longer live gets 0 (all dead).
    for (at, _) in flora.grass_cells(sim) { if let Some(v) = flora.grass_volatile_at(sim, at) { now.insert(at, v); } }
    // On two levels only the cells rot already tracks are labelled: a label
    // adopts a cell, and the whole meadow's living soil adopted is slow and
    // wrong (WO22: rot tracks dead things and the ground round them there).
    // So every path that adopts calls this after its adoptions: advance_rot
    // (after taking ground laid bare), a death, grow_days (after dead wood)
    // and a tick that adopted a tool's edit.
    if sim.levels.is_some() { now.retain(|at, _| rot.patches.contains_key(at)) }
    for c in last.keys() { if !now.contains_key(c) { rot.set_live_volatile(*c, 0, sim) } }
    for (&c, &v) in &now { rot.set_live_volatile(c, v, sim) }
    // Humus rots slower under living plants. Looked at afresh only as they grow
    // (`grow_days`): it takes 27 ms in the 50 m valley.
    if !rot.knows_cover() { rot.set_covered(flora.covered_columns(sim)) }
    *last = now;
}
