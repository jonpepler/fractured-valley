//! Bodies that walk, climb, hug, fall and eat, acting physically on the
//! world (WO24; decisions 22.1, 22.2, 22.4).
//!
//! Off by default: nothing in fv-core calls this crate. A caller that wants
//! bodies holds a [`Bodies`] and calls [`Bodies::step`] after each
//! `Sim::step`. Everything a body gives to or takes from the world (heat to
//! the air, matter picked up or eaten) is written to cells and booked as
//! command input (`Books::commands`, `Books::commands_mass`), exactly as a
//! test or a player's edit is, so the world's books stay exact; the body's
//! own books hold the other side (see [`body`]).
//!
//! The sim never reads a pose: [`pose`] draws one from the body state, for
//! the renderer only (`fv_draw::Figure`).

pub mod air;
pub mod bleed;
pub mod body;
pub mod bone;
pub mod breath;
pub mod collapse;
pub mod climb;
pub mod die;
pub mod drink;
pub mod eat;
pub mod fall;
pub mod fly;
pub mod food;
pub mod graze;
pub mod ground;
pub mod joint;
pub mod land;
pub mod lying;
pub mod pose;
pub mod rest;
pub mod save;
pub mod sight;
pub mod tee;
pub mod units;
pub mod urine;
pub mod walk;
pub mod water;
pub mod wild;
pub mod wounds;

use body::*;
use fv_core::sim::Sim;
use units::*;

/// Heat leaves a body every this many ticks (1 s): fewer cell writes, the
/// same heat. Each body has its own tick of them ([`its_second`]).
pub const HEAT_EVERY: u64 = 20;
/// Whether body `id` breathes, gives its heat and bleeds on this tick: one in
/// [`HEAT_EVERY`], by its number, so a crowd's work is spread over the second.
pub fn its_second(id: u64, tick: u64) -> bool { tick % HEAT_EVERY == id.wrapping_sub(1) % HEAT_EVERY }
/// How fast a body sheds the heat it holds, each [`HEAT_EVERY`]: a steady
/// [`HEAT_UJ_BASE`] (a person at rest sheds its ~80–100 W basal heat), plus
/// 1/[`HEAT_TAU`] of what it holds over that (Newton's cooling: heat made
/// faster than that, by a sprint or a hard landing, warms the body and
/// leaves over the next half minute or so, as a real body's does).
pub const HEAT_UJ_BASE: i64 = 100_000_000 * HEAT_EVERY as i64 / 20;
pub const HEAT_TAU: i64 = 30;
/// The share of the shed heat that goes by conduction through the feet to
/// the cells they stand on, 1/n (a few % at rest; DESIGN).
pub const GROUND_SHARE: i64 = 20;
/// The least share of a landing's heat that goes into the ground under the body
/// at once, ‰ (the rest is the body's: tissues, then the air) \[U\]. (By `land`'s sum rock takes next to none of a
/// landing, and the legs nearly all. This is a stand-in for how fast that leaves them.)
pub const IMPACT_GROUND_PERMILLE: i128 = 750;

/// What a mind (or a test) asks a body to do.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Act {
    /// Stop where it is (`Stopped`). On a wall: step off onto the ground if
    /// the feet are within a step of it, else `Refused` (use `LetGo`).
    Stand,
    /// Walk (or run) to `goal` at `speed` µm/tick (> 0, else `Refused`).
    WalkTo { goal: [i64; 2], speed: i64 },
    ClimbTo { goal: [i64; 3] },
    /// Let go of the wall and drop (climbing only).
    LetGo,
    Hug { partner: u64 },
    Carry { partner: u64 },
    Eat { hand: usize },
    /// Reach for the cell at `cell` and take matter from it into `hand`
    /// (`eat`: `Took` when the hand is back). A person kneels first for a
    /// cell at its feet, and stands up after (`rest`: `Took` once up).
    Take { cell: [i64; 3], hand: usize },
    /// Drink up to `mass` µg from the open water in `cell`, which must be in
    /// reach (`drink`): `Drank` once it is up again. Only a mind's choice
    /// should call this.
    Drink { cell: [i64; 3], mass: i64 },
    /// A four-footed body crops grass or leaves by mouth at `cell`, which must be in
    /// reach, and round it, up to `dry` µg of dry matter (`graze`): `Ate` once its head
    /// is up again. Others: `Refused`.
    Graze { cell: [i64; 3], dry: i64 },
    /// Empty its bladder where it is, standing or at rest, still
    /// (`urine`): `Relieved` at once, and it goes on as it was. `Refused` with
    /// nothing in it, on the move, or with no soil in reach.
    Relieve,
    /// A quadruped settles into a still posture (`wild`), a person into
    /// one of theirs (`wild::Posture::PERSON`: stoop, kneel, sit, lie;
    /// `rest`): `Posed` when settled. Another's posture: `Refused`.
    Posture(wild::Posture),
    /// A quadruped crouches and leaps at `target` (µm, on the ground's
    /// top), forefeet first (`wild`): `Pounced` on landing. People:
    /// `Refused`.
    Pounce { target: [i64; 3] },
    /// A bird takes off (a crouch, a leg push), flies by flap-bounding to
    /// `goal` (µm) and lands on the top face there (`fly`): `Landed` on
    /// touch-down; into a wall, the fall's `Fell`. In the air, a new
    /// `FlyTo` re-aims it; anything else is `Refused`. Others: `Refused`.
    FlyTo { goal: [i64; 3] },
}

/// Every body, in id order (the order they act in: deterministic).
#[derive(Clone, Debug, Default, Hash)]
pub struct Bodies {
    pub list: Vec<Body>,
    /// The force each body puts on the cells it stands on, this tick:
    /// (cell, µN downward), sorted by cell. For the structure check.
    pub loads: Vec<([i64; 3], i64)>,
    /// Outcomes of acts that a new act ended (`Interrupted`, and an eat's
    /// `Ate` so far), given out at the start of the next [`Bodies::step`].
    pub pending: Vec<(u64, Outcome)>,
    /// The least id [`Bodies::place`] may give: past every id ever used, so
    /// a dead body's is never given again.
    pub next_id: u64,
    /// What the dead left off the books (`die`).
    pub died: Died,
    /// What living bodies' blood and urine held that the soil can't at the right
    /// temperature, q (`bleed`): they gave this and what the world's books
    /// took. Saved.
    pub soaked_q: i128,
    /// How many times a body has bled, emptied its bladder or let dung go onto the ground:
    /// `soaked_q` moves only with it. Saved.
    pub pours: u64,
    /// The month they digest leaves by (`food`). Not saved.
    pub month: food::Month,
    /// People see where they step only by what light there is, and trip in the dark
    /// (`sight`). Off unless asked for: their minds have to know to slow down.
    pub eyes: bool,
    /// Living bodies push aside the air where they are (`air`). Off until the engine's flow leaves the air of a
    /// closed room even when there is more or less of it than fits
    /// (`fv-core/tests/sealed_room.rs`): a body makes it so, and it piles up in a corner.
    pub airs: bool,
    /// Where urine has gone since the caller last took these: for fv-rot
    /// (`urine`).
    pub wetted: Vec<urine::Wetted>,
    /// Blood in the soil that the caller hasn't told fv-rot of yet (`bleed`): one
    /// for each cell. The caller takes them after each step, as
    /// fv-wasm's sandbox does once rot runs there; till then, and in a world with no
    /// rot, both lists grow, and are saved.
    pub bloodied: Vec<bleed::Soaked>,
}

/// The running total of deaths (`die`): how many, the fat's food energy the
/// flesh doesn't hold (`die_fat`), and the sum of their `die_unplaced` lines, what else the bodies' books held that the world's
/// didn't take (q, µg; either sign). Saved, so the books show where it
/// went after a restore too.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Died { pub deaths: u64, pub fat_q: i128, pub unplaced_q: i128, pub unplaced_mass: i128 }

/// Bring the CPU's cells up to date when a GPU keeps them between ticks
/// (`Sim::cells_hook`; nothing to do otherwise). Everything here that reads
/// or writes cells between ticks calls it first: a stale cell read, then
/// written back, would undo the GPU's ticks and put the books out.
pub(crate) fn fresh_cells(sim: &mut Sim) {
    if let Some(h) = sim.cells_hook.as_mut() { h(&mut sim.world, &mut sim.light, fv_core::sim::Need::Cells) }
}

/// The most cells one body in the air feels for twigs in a tick ([`Bodies::feel_twigs`]); a fall at 60 m/s with a run beside it looks at some 200.
const MOST_FELT: i64 = 20_000;

impl Bodies {
    /// Everything about every body as one number, the same on any machine:
    /// from the live state itself (a derived `Hash`), not its saved bytes, so
    /// a field a save left out would show ([`save::take`]).
    pub fn digest(&self) -> u64 {
        let mut h = save::Digest::new();
        std::hash::Hash::hash(self, &mut h);
        std::hash::Hasher::finish(&h)
    }

    pub fn add(&mut self, b: Body) {
        self.next_id = self.next_id.max(b.id.saturating_add(1));
        self.list.push(b);
        self.list.sort_by_key(|b| b.id);
    }

    /// Place a new body of `build` (its `Build::mass`, and
    /// its fat's food energy in store: [`Build::store_uj`]) standing on
    /// the top of the solid under cell (x, y, z), or in the air there if
    /// there's none (then it falls). Returns its id: one past the largest
    /// ever used. (With the state kept on a GPU, `Sim::sync` first.)
    pub fn place(&mut self, x: i64, y: i64, z: i64, build: Build, w: &fv_core::world::World) -> u64 {
        let id = self.next_id.max(1).max(self.list.iter().map(|b| b.id + 1).max().unwrap_or(1));
        let mut b = Body::new(id, build, build.mass, [x * CELL + CELL / 2, y * CELL + CELL / 2, z * CELL], build.store_uj());
        let sz = ground::support_of(&b, w, x, y, z - 1, 0, z.max(0)).map(|s| s + 1).unwrap_or(z);
        b.pos[2] = sz * CELL;
        b.bone = bone::draw(w.seed, id);
        if ground::blocks(&b, w, [x, y, sz - 1]) { walk::stand_feet(&mut b, w) } else { b.mode = Mode::Fall { from_z: b.pos[2] } }
        self.add(b);
        id
    }

    /// The landings made in the last step (`tick` is the world's now), by body: how hard each came down, on what
    /// and how fast (`land`). For whoever makes sound of them, say.
    pub fn landings(&self, tick: u64) -> impl Iterator<Item = (u64, &land::Landing)> {
        self.list.iter().filter_map(move |b| b.landed.as_ref().filter(|l| l.tick == tick).map(|l| (b.id, l)))
    }

    /// Every body as the renderer draws it this frame (`frac` of the way to
    /// the next tick). View only: nothing here flows back.
    pub fn figures(&self, w: Option<&fv_core::world::World>, tick: u64, frac: f32) -> Vec<fv_draw::Figure> {
        pose::figures(&self.list, w, tick, frac)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Body> { self.list.iter_mut().find(|b| b.id == id) }

    /// Start an act. Returns its outcome at once if it ends at once
    /// (`Refused`, `Stopped`), else `None` and the outcome comes from
    /// [`Bodies::step`] (a take's `Took` when the hand is back). A walk,
    /// eat, take or climb that the new act replaces ends `Interrupted` (an
    /// eat also with its `Ate` so far, a take with its `Took` if the hand
    /// already holds the matter), reported by the next step.
    ///
    /// Told something while it goes too fast to stop at once, it brakes first, and
    /// only tries it where it stops ([`Body::next`]): what can't be done (eating
    /// from an empty hand, climbing nothing) ends the walk too, and is `Refused`
    /// then. Told to take, drink, climb or pounce at something it doesn't face, it
    /// turns to it on the spot first (`Mode::Walk`, [`Body::toward`]), braking before
    /// that if it runs. Told the same again as it brakes or turns, it goes on. Busy
    /// turning, it can be told to stand, walk, climb, pounce or settle instead, but a
    /// take, a drink or a meal is `Refused`, as while it is busy with one. Refused at
    /// once, an act changes nothing for one who stands, walks, brakes or turns; one
    /// settled in a posture or crouched to leap gets up out of it all the same.
    pub fn act(&mut self, id: u64, act: Act, sim: &mut Sim) -> Option<Outcome> {
        if let Act::WalkTo { speed, .. } = act { if speed <= 0 { return Some(Outcome::Refused) } }
        // A baby doesn't walk yet, nor climb or carry (WHO's median for walking
        // alone is 12 months).
        let baby = |id: u64| self.list.iter().any(|b| b.id == id && matches!(b.build.who, Who::Woman { age: 0 } | Who::Man { age: 0 }));
        if matches!(act, Act::WalkTo { .. } | Act::ClimbTo { .. } | Act::Carry { .. }) && baby(id) { return Some(Outcome::Refused) }
        // On a broken leg nobody gets up, or does what is done standing (`bone`). (In the air or on a wall it is as it was.)
        let lame = self.list.iter().any(|b| b.id == id && !b.wounds.bears_weight() && !matches!(b.mode, Mode::Fall { .. } | Mode::Climb(_) | Mode::Joint(_)) && !wild::flying(b));
        if lame { return Some(Outcome::Refused) }
        fresh_cells(sim);
        // Four feet (and birds) don't climb, hug or carry (yet).
        let quad = |id: u64| self.list.iter().any(|b| b.id == id && b.build.plan != Plan::Biped);
        let four = |id: u64| self.list.iter().any(|b| b.id == id && b.build.quad().is_some());
        let bird = |id: u64| self.list.iter().any(|b| b.id == id && b.build.wing().is_some());
        match act {
            Act::ClimbTo { .. } if quad(id) => return Some(Outcome::Refused),
            Act::Hug { partner } | Act::Carry { partner } if quad(id) || quad(partner) => return Some(Outcome::Refused),
            Act::Posture(p) if quad(id) == p.person() => return Some(Outcome::Refused),
            Act::Pounce { .. } if !four(id) => return Some(Outcome::Refused),
            Act::FlyTo { .. } if !bird(id) => return Some(Outcome::Refused),
            _ => {}
        }
        let pending = &mut self.pending;
        let b = self.list.iter_mut().find(|b| b.id == id)?;
        // Where it was drawn going, for its picture only.
        if !b.drawn.0.is_some_and(|d| d.new) {
            if let Some((v, facing)) = walk::next_way(b) {
                b.drawn = Drawn(Some(DrawnAt { at: [b.pos[0] + v[0], b.pos[1] + v[1]], facing, new: true }));
            }
        }
        if act == Act::Stand && b.can_rise() && matches!(b.mode, Mode::Lie { .. } | Mode::Collapse(_)) {
            b.mode = Mode::Lie { ticks: collapse::GETS_UP };
            if b.rise == Rise::Chosen { b.rise = Rise::Asked }
            return None;
        }
        if matches!(b.mode, Mode::Fall { .. } | Mode::Lie { .. } | Mode::Collapse(_)) || b.faint != wounds::Faint::No { return Some(Outcome::Refused) }
        // In the air, or landing, a pounce runs its course.
        if matches!(&b.mode, Mode::Pounce(p) if p.stage != wild::Stage::Crouch) { return Some(Outcome::Refused) }
        // Pushing off or in the air, a bird can only re-aim.
        if let Mode::Fly(f) = &mut b.mode {
            if matches!(f.stage, fly::Stage::Push | fly::Stage::Air) {
                return match act {
                    Act::FlyTo { goal } if ground::inside_xy(&sim.world, goal[0].div_euclid(CELL), goal[1].div_euclid(CELL)) => { f.goal = goal; None }
                    _ => Some(Outcome::Refused),
                };
            }
        }
        if act == Act::Relieve { return Some(urine::relieve(b, sim, &mut self.wetted, &mut self.soaked_q, &mut self.pours)) }
        // A body in a hug or a carry answers through the joint act.
        if matches!(b.mode, Mode::Joint(_)) { return joint::act(&mut self.list, id, &act, &sim.world, &mut self.pending) }
        // A person resting gets down, up, or takes from the kneel (`rest`).
        if matches!(b.mode, Mode::Rest(_)) { return rest::act(b, &act, sim, pending) }
        // A climber can only re-aim, step off or let go.
        if matches!(b.mode, Mode::Climb(_)) {
            return match act {
                Act::ClimbTo { goal } => climb::start(b, &sim.world, goal),
                Act::Stand => {
                    if climb::step_off(b, &sim.world) { pending.push((id, Outcome::Interrupted)); Some(Outcome::Stopped) } else { Some(Outcome::Refused) }
                }
                Act::LetGo => {
                    b.feet = [None, None];
                    b.mode = Mode::Fall { from_z: b.pos[2] };
                    pending.push((id, Outcome::Interrupted));
                    None
                }
                _ => Some(Outcome::Refused),
            };
        }
        // Asked for the posture it is in or settling into: nothing changes
        // (settled: `Posed` again at once).
        if let (Act::Posture(p), Mode::Posture(cur)) = (&act, &b.mode) {
            if cur.posture == *p { return cur.settled().then_some(Outcome::Posed(*p)) }
        }
        let was_walk = matches!(b.mode, Mode::Walk { .. });
        let was_eat = matches!(b.mode, Mode::Eat(_));
        let was_take = matches!(b.mode, Mode::Take(_));
        let was_drink = matches!(b.mode, Mode::Drink(_) | Mode::Graze(_));
        // Only standing still or a new walk replaces an eat, a take or a drink.
        if (was_eat || was_take || was_drink) && !matches!(act, Act::Stand | Act::WalkTo { .. }) { return Some(Outcome::Refused) }
        // On the move it brakes first, and then does it ([`Body::next`]). (A leap at
        // what it faces, or a take-off, goes from a run.)
        // (Told again what it is already braking or turning for: it goes on with it.)
        if b.next.as_ref() == Some(&act) { return None }
        let (told, turn) = (b.next.take(), b.turn);
        if was_walk && !matches!(act, Act::WalkTo { .. } | Act::LetGo | Act::Pounce { .. } | Act::FlyTo { .. }) {
            if let Some(goal) = walk::stops_at(b) {
                if let Mode::Walk { goal: g, .. } = &mut b.mode { *g = goal }
                b.next = Some(act);
                pending.push((id, Outcome::Interrupted));
                return None;
            }
        }
        if was_eat {
            pending.push((id, Outcome::Interrupted));
            if let Some(o) = eat::stop(b) { pending.push((id, o)) }
        }
        if was_take {
            // The hand comes back at once, with whatever it holds.
            pending.push((id, Outcome::Interrupted));
            if let Some(o) = eat::stop_take(b) { pending.push((id, o)) }
            b.mode = Mode::Stand;
        }
        if was_drink {
            pending.push((id, Outcome::Interrupted));
            if let Some(o) = drink::stop(b).or_else(|| graze::stop(b)) { pending.push((id, o)) }
            b.mode = Mode::Stand;
        }
        // A posture or a crouch the new act replaces (a lying body gets up).
        if matches!(b.mode, Mode::Posture(_)) { if let Some(o) = wild::leave(b, &sim.world) { pending.push((id, o)) } }
        if matches!(b.mode, Mode::Pounce(_)) { pending.push((id, Outcome::Interrupted)); b.mode = Mode::Stand }
        // A crouch before take-off is cut short; a landing is already over.
        if let Mode::Fly(f) = &b.mode {
            if f.stage == fly::Stage::Crouch { pending.push((id, Outcome::Interrupted)) }
            b.mode = Mode::Stand;
        }
        let was = b.clone();
        b.toward = None;
        // (Whatever it does now, it isn't turning as it walks.)
        if !matches!(act, Act::WalkTo { .. }) { b.turn = 0 }
        let r = match act {
            Act::Stand => { b.set_velocity_muscle([0; 3]); walk::stand_feet(b, &sim.world); b.mode = Mode::Stand; Some(Outcome::Stopped) }
            Act::WalkTo { goal, speed } => { b.mode = Mode::Walk { goal, speed }; None }
            Act::ClimbTo { goal } => climb::start(b, &sim.world, goal),
            Act::LetGo => Some(Outcome::Refused),
            Act::Take { cell, hand } if b.build.plan == Plan::Biped && rest::at_feet(b, cell) => rest::take_kneeling(b, cell, hand, sim),
            Act::Take { cell, hand } => eat::take(b, cell, hand, sim),
            Act::Drink { cell, mass } => drink::start(b, cell, mass, sim),
            Act::Graze { cell, dry } => graze::start(b, cell, dry, sim),
            Act::Eat { hand } => eat::start(b, hand, &sim.world.subs, self.month.0),
            Act::Hug { partner } => joint::hug(&mut self.list, id, partner, sim.world.tick),
            Act::Carry { partner } => joint::carry(&mut self.list, id, partner, sim.world.tick),
            Act::Posture(p) if p.person() => rest::start(b, &sim.world, p),
            Act::Posture(p) => wild::start(b, &sim.world, p),
            Act::Pounce { target } => wild::pounce(b, &sim.world, target),
            Act::FlyTo { goal } => fly::start(b, &sim.world, goal),
            Act::Relieve => unreachable!("answered above"),
        };
        // Refused as it walks: it goes on, and does what it was braking for.
        if was_walk && r == Some(Outcome::Refused) {
            if let Some(b) = self.get_mut(id) { *b = was; (b.next, b.turn) = (told, turn) }
        } else if r.is_none() && matches!(act, Act::Take { .. } | Act::Drink { .. } | Act::Graze { .. } | Act::ClimbTo { .. } | Act::Pounce { .. }) {
            // It can, but it would have to swing round to: it turns to it first.
            let b = self.get_mut(id).expect("it acts");
            let to = b.facing;
            if walk::face(was.facing, to) != to {
                *b = was;
                // (On the run, a leap: it brakes before it turns, and then thinks again.)
                if let (Some(goal), Mode::Walk { goal: g, .. }) = (walk::stops_at(b), &mut b.mode) {
                    *g = goal;
                    b.next = Some(act);
                    self.pending.push((id, Outcome::Interrupted));
                    return None;
                }
                b.set_velocity_muscle([0; 3]);
                (b.next, b.toward) = (Some(act.clone()), Some(to));
                b.mode = Mode::Walk { goal: [b.pos[0], b.pos[1]], speed: walk::MINCE };
            }
        }
        if was_walk && r != Some(Outcome::Refused) && matches!(act, Act::Stand | Act::WalkTo { .. } | Act::ClimbTo { .. } | Act::Posture(_) | Act::Pounce { .. } | Act::FlyTo { .. }) {
            self.pending.push((id, Outcome::Interrupted));
        }
        r
    }

    /// Body `id` starts to die: its muscles let go, and it comes down
    /// (`collapse`). A hug or a carry it is in ends. [`Outcome::Collapsed`]
    /// comes when it lies still, for the caller to call [`Bodies::die`];
    /// at the next step for one that lies down already, and for animals and
    /// birds, which don't fall yet. `false` if there is no such body or it
    /// is coming down already.
    pub fn collapse(&mut self, id: u64, sim: &Sim) -> bool {
        let Some(i) = self.list.iter().position(|b| b.id == id) else { return false };
        if self.list[i].faint == wounds::Faint::Dying { return false }
        // (Four feet and birds don't fall yet: they stop, and it does nothing more.)
        if self.list[i].build.plan != Plan::Biped && matches!(self.list[i].mode, Mode::Walk { .. }) { walk::stop(&mut self.list[i], &sim.world) }
        (self.list[i].next, self.list[i].toward) = (None, None);
        self.list[i].faint = wounds::Faint::Dying;
        if matches!(self.list[i].mode, Mode::Collapse(_)) {
            // One who lies there already has only to be told of. (Fainted, or tripped.)
            if collapse::down(&self.list[i]) { self.pending.push((id, Outcome::Collapsed)) }
            return true;
        }
        self.let_go(id, &sim.world);
        wounds::leave_off(&mut self.list[i], &mut self.pending);
        if !collapse::start(&mut self.list[i], &sim.world, sim.world.tick) { self.pending.push((id, Outcome::Collapsed)) }
        true
    }

    /// Ends the joint act of `id`'s partner, as `id` dies.
    fn let_go(&mut self, id: u64, w: &fv_core::world::World) {
        for p in self.list.iter_mut() {
            let Mode::Joint(j) = &p.mode else { continue };
            if j.partner != id { continue }
            match j.role {
                joint::Role::Carried => {
                    // Down off the dead carrier's shoulder: on its feet if
                    // there is ground under it, else it falls.
                    let c = p.feet_cell();
                    if ground::solid(w, [c[0], c[1], c[2] - 1]) { walk::stop(p, w) } else { p.feet = [None, None]; p.mode = Mode::Fall { from_z: p.pos[2] } }
                }
                _ => walk::stop(p, w),
            }
            self.pending.push((p.id, Outcome::Interrupted));
        }
        self.pending.retain(|o| o.0 != id);
    }

    /// Breaks the living branches that the bodies on them are too heavy for: each limb comes
    /// loose whole and falls, and whoever was on it falls too, or loses that hold. `breaks` says
    /// which cells come off under the weights it is given, mN a cell, limb by limb (fv-plants'
    /// `Flora::breaks`); it is asked only when somebody's weight is on wood, and as often as the
    /// engine looks at its joints, half way between (about 1.4 ms for a tree of 2,400 cells of
    /// wood; eight times more in a tick in which somebody goes through one). For the caller to call every tick, before [`Self::write_loads`], where there are trees; without it wood
    /// bears whatever the engine's joints do. How many limbs broke.
    ///
    /// Who is about to come down on wood, in the coming tick, does so with the whole force of the
    /// landing (`land`), and is looked at every tick. What breaks under that stops nobody: the fall
    /// goes on, slowed by what the legs and the branch took till it broke.
    ///
    /// Gaps (27 Dec 2026, owner WO24): a runner can cross a thin branch between two looks, or be
    /// off the ground at one; a branch doesn't bend first, so one that would sway down under a
    /// landing breaks a little too soon (29 Dec); a plank (wood no tree answers for) feels a landing
    /// when the engine next looks at its joints, up to half a second on, so it stops the fall first, and so does a
    /// limb that has to wait for its bricks to be fine;
    /// leaves in a crown that fill a fifth of their cell give footing (`ground::solid`);
    /// climbers don't yet choose their holds by what a branch bears; a save
    /// taken while a limb waits for its bricks to be fine doesn't keep that it waits.
    /// Small ones: who sits on a branch that goes, with ground under their soles, is told of a
    /// fall of nothing; an animal doesn't plant a lost forefoot again till it moves; a bedded one
    /// still weighs on cells that have gone. For WO25: the tree doesn't know that the limb is
    /// gone (as when one is cut or burns off), so in spring it may put a little wood where it was.
    pub fn snap_branches(&mut self, sim: &mut Sim, mut breaks: impl FnMut(&fv_core::world::World, &[([usize; 3], i64)]) -> Vec<Vec<[usize; 3]>>) -> usize {
        let mut broke = 0;
        // (Through one, somebody may come down on the next in the same tick.)
        loop {
            let (n, through) = self.snap_once(sim, &mut breaks);
            broke += n;
            if !through { return broke }
        }
    }

    /// One look of [`Self::snap_branches`]: how many limbs broke, and whether somebody goes through one.
    #[allow(clippy::type_complexity)]
    fn snap_once(&mut self, sim: &mut Sim, breaks: &mut dyn FnMut(&fv_core::world::World, &[([usize; 3], i64)]) -> Vec<Vec<[usize; 3]>>) -> (usize, bool) {
        fn on_wood(w: &fv_core::world::World, all: &[([i64; 3], i64)]) -> Vec<([usize; 3], i64)> {
            let mut sum = std::collections::BTreeMap::new();
            for (c, f) in all.iter().filter(|(c, f)| *f > 0 && w.inside(c[0], c[1], c[2])) {
                let c = c.map(|v| v as usize);
                if w.try_idx(c[0], c[1], c[2]).is_some() && matches!(w.get(c[0], c[1], c[2]).substance, fv_core::substance::WOOD | fv_core::substance::KINDLING) { *sum.entry(c).or_insert(0) += f }
            }
            sum.into_iter().map(|(c, f)| (c, (f + 999) / 1000)).collect()
        }
        let every = sim.structure_every.max(1);
        // Who comes down on wood in the coming tick does so with all the force of it.
        let mut hits = Vec::new();
        if self.list.iter().any(|b| matches!(b.mode, Mode::Fall { .. }) || wild::flying(b)) {
            fresh_cells(sim);
            hits = self.list.iter().enumerate().filter_map(|(i, b)| land::next(b, &sim.world).map(|l| (i, l))).filter(|(_, l)| !on_wood(&sim.world, &[(l.cell, l.force)]).is_empty()).collect();
        }
        if hits.is_empty() && (sim.world.tick + every / 2) % every != 0 { return (0, false) }
        // (Who landed on one just now still weighs what it hit with, should the limb have had to wait: below.)
        let standing = self.pressing(&sim.world);
        // (Those of `hits` that `who` says, with `part` in 128 of their force.)
        let with = |who: &dyn Fn(&[i64; 3]) -> bool, part: i64| -> Vec<([i64; 3], i64)> {
            standing.iter().copied().chain(hits.iter().map(|(_, l)| (l.cell, if who(&l.cell) { (l.force as i128 * part as i128 / 128) as i64 } else { l.force }))).collect()
        };
        let all = with(&|_| false, 0);
        if on_wood(&sim.world, &all).is_empty() { return (0, false) }
        fresh_cells(sim);
        let on = on_wood(&sim.world, &all);
        if on.is_empty() { return (0, false) }
        let mut limbs = breaks(&sim.world, &on);
        // (Each cell comes off once, whichever of two trees grown together it is counted to.)
        let mut once = std::collections::BTreeSet::new();
        for l in &mut limbs { l.retain(|c| once.insert(*c)) }
        limbs.retain(|l| !l.is_empty());
        // (One that reaches into coarse bricks waits till they are fine, as the engine's do.)
        if let Some(lv) = sim.levels.as_mut() {
            let brick = |p: &[usize; 3]| p.map(|v| (v / fv_core::world::B) as i32);
            limbs.retain(|l| {
                let soon: std::collections::BTreeSet<[i32; 3]> = l.iter().map(brick).filter(|k| lv.is_coarse_key(*k)).collect();
                lv.refine_soon.extend(&soon);
                soon.is_empty()
            });
        }
        if limbs.is_empty() { return (0, false) }
        // Who comes down on one that breaks goes through it, slowed by what it took. The force it held is found by
        // halves, for all who hit it together, to a 128th of theirs.
        let mut through = Vec::new();
        for limb in &limbs {
            let of: std::collections::BTreeSet<[i64; 3]> = hits.iter().map(|h| h.1.cell).filter(|c| limb.contains(&c.map(|v| v as usize))).collect();
            if of.is_empty() { continue }
            let (mut held, mut broken) = (0, 128);
            while broken - held > 1 {
                let part = (held + broken) / 2;
                let off = breaks(&sim.world, &on_wood(&sim.world, &with(&|c| of.contains(c), part)));
                if off.iter().flatten().any(|c| of.contains(&c.map(|v| v as i64))) { broken = part } else { held = part }
            }
            through.extend(hits.iter().filter(|h| of.contains(&h.1.cell)).map(|&(i, l)| (i, l, (l.force as i128 * held as i128 / 128) as i64)));
        }
        let falls_on = !through.is_empty();
        for (i, l, held) in through { land::through(&mut self.list[i], &sim.world, &l, held) }
        // It lets go of what it grew from, and of anything it was joined to.
        let gone: std::collections::BTreeSet<[usize; 3]> = limbs.iter().flatten().copied().collect();
        for c in &gone {
            for (a, bit) in [fv_core::cell::BOND_X, fv_core::cell::BOND_Y, fv_core::cell::BOND_Z].into_iter().enumerate() {
                let mut q = *c;
                if q[a] == 0 { continue }
                q[a] -= 1;
                if !gone.contains(&q) && sim.world.try_idx(q[0], q[1], q[2]).is_some() { sim.world.get_mut(q[0], q[1], q[2]).bonds &= !bit }
            }
        }
        for l in &limbs { sim.bodies.note_broken(sim.world.tick, &l[..1]) }
        let mut tally = Default::default();
        sim.bodies.detach_batch(&mut sim.world, &limbs, &mut tally);
        sim.books.record(&tally);
        // Nobody's foot is planted on what has gone (who stands plants it again, if there is
        // ground), and who walks with nothing left to stand on falls, moving on as it was.
        // (Doing anything else, it looks to its footing or its holds itself, in `step`.)
        let gone = |c: [i64; 3]| c.iter().all(|v| *v >= 0) && gone.contains(&c.map(|v| v as usize));
        for b in self.list.iter_mut() {
            let c = b.feet_cell();
            let mut lost = gone([c[0], c[1], c[2] - 1]);
            for f in b.feet.iter_mut().chain(b.fore.iter_mut()) { if f.as_ref().is_some_and(|p| gone(p.cell)) { *f = None; lost = true } }
            // (Its other foot may be on a twig, which is felt for again before the step.)
            if lost && matches!(b.mode, Mode::Walk { .. }) && !supported(b, &sim.world) && !b.plants().any(|p| ground::wood(&sim.world, p.cell)) {
                b.lift_feet();
                b.turn = 0;
                b.mode = Mode::Fall { from_z: b.pos[2] };
            }
        }
        (limbs.len(), falls_on)
    }

    /// Everybody about to tread, land or perch on wood in the coming tick feels whether it bears them. `bears` says what weight each cell
    /// it is given holds, mN (fv-plants' `Flora::bears`), or `None` where no living tree has wood. So a thin twig carries
    /// a tit, even one that hardly fills its cell, and isn't footing for a man, however much of a cell it fills. For the caller to
    /// call before every [`Self::step`] where there are trees; without it wood is footing by how much of its cell it fills, as anything
    /// else ([`ground::solid`]). It is asked only when there is wood in the way.
    ///
    /// Who walks needs it to bear their weight; who comes down on it, the force of that (`land`). Of a twig a foot is on already it is
    /// only asked whether it still is a living tree's ([`Self::snap_branches`] sees to the weight): dead wood that burns or rots away
    /// under somebody holds them no longer than anything else would. Gap: a foot put down a step ahead isn't felt for.
    pub fn feel_twigs(&mut self, sim: &mut Sim, mut bears: impl FnMut(&fv_core::world::World, &[[usize; 3]]) -> Vec<Option<i64>>) {
        fresh_cells(sim);
        let w = &sim.world;
        // (All of them asked at once, as each time goes through the trees.) Whose, where, and what it has to bear, mN.
        let mut asked: Vec<(usize, [i64; 3], i128)> = Vec::new();
        for (who, b) in self.list.iter().enumerate() {
            let (here, v) = (b.pos, b.vel);
            let at = b.feet_cell();
            let bird = b.build.wing().is_some();
            let mut cells: Vec<[i64; 3]> = Vec::new();
            let air = matches!(b.mode, Mode::Fall { .. }) || wild::flying(b);
            if air {
                // (All it may pass through, whichever way it turns.)
                let r = if bird { 1 } else { 0 };
                let to = cell_of([here[0] + v[0], here[1] + v[1], here[2] + v[2] - G]);
                let (lo, hi) = ([at[0].min(to[0]) - r, at[1].min(to[1]) - r, at[2].min(to[2]) - 1], [at[0].max(to[0]) + r, at[1].max(to[1]) + r, at[2]]);
                let long = (0..3).map(|k| (to[k] - at[k]).abs()).max().unwrap();
                if (0..3).map(|k| (hi[k] - lo[k] + 1).max(0)).product::<i64>() <= MOST_FELT {
                    for z in lo[2]..=hi[2] { for y in lo[1]..=hi[1] { for x in lo[0]..=hi[0] { cells.push([x, y, z]) } } }
                } else {
                    // (Faster than anybody falls or flies, which only a save can say: straight along its way, so it takes no longer.)
                    for s in 0..=long { let c: [i64; 3] = core::array::from_fn(|k| at[k] + (to[k] - at[k]) * s / long); cells.push([c[0], c[1], c[2] - 1]); cells.push(c); }
                    cells.sort_unstable();
                    cells.dedup();
                }
                // (What fills its cell stops the fall, and breaks if it must: `snap_branches`.)
                cells.retain(|c| ground::wood(w, *c) && !ground::solid(w, *c));
            } else if let Mode::Walk { .. } = b.mode {
                let cols: Vec<[i64; 2]> = if bird { (0..9).map(|k| [at[0] - 1 + k % 3, at[1] - 1 + k / 3]).collect() } else {
                    let g = walk::grip(b);
                    let [x, y] = [0, 1].map(|k| (here[k] + v[k].min(0) - g).div_euclid(CELL)..=(here[k] + v[k].max(0) + g).div_euclid(CELL));
                    y.flat_map(|y| x.clone().map(move |x| [x, y])).filter(|c| *c != [at[0], at[1]]).collect()
                };
                for c in cols { for z in at[2] - 1 - b.build.down_rows()..at[2] + b.build.up_rows() { cells.push([c[0], c[1], z]) } }
                cells.retain(|c| ground::wood(w, *c) && !ground::blocks(b, w, [c[0], c[1], c[2] + 1]));
            }
            let speed = isqrt(v.iter().map(|&q| q as i128 * q as i128).sum()) as i64 + G;
            let on = |c: [i64; 3]| ground::wood(w, c) && !ground::solid(w, c);
            let mut under: Vec<[i64; 3]> = b.plants().map(|p| p.cell).filter(|c| on(*c)).collect();
            under.dedup();
            cells.retain(|c| !under.contains(c));
            asked.extend(under.into_iter().map(|c| (who, c, 0)));
            asked.extend(cells.into_iter().map(|c| (who, c, if air { land::weigh(b, w, c, speed).force } else { b.weight_un() as i128 / 1000 })));
        }
        if asked.is_empty() { return }
        let ask: Vec<[usize; 3]> = asked.iter().map(|a| a.1.map(|v| v as usize)).collect();
        let bears = bears(w, &ask);
        for ((who, c, need), mn) in asked.into_iter().zip(bears) { if let Some(mn) = mn { self.list[who].twigs.push((c, mn as i128 >= need)) } }
    }

    /// The bodies' weight on the cells under them ([`loads`]), and with the force of it whoever has just landed
    /// ([`land::Landing::until`]): each peak lasts a moment, so of landings on one cell in different ticks only the
    /// hardest tick's counts.
    fn pressing(&self, world: &fv_core::world::World) -> Vec<([i64; 3], i64)> {
        let mut ticks = std::collections::BTreeMap::new();
        let mut parts = Vec::new();
        for (b, l) in self.list.iter().filter_map(|b| b.landed.as_ref().filter(|l| (l.tick..l.until).contains(&world.tick) && !l.wall).map(|l| (b, l))) {
            // (Half of it on each sole, where there is ground under both.)
            let f = (l.force - b.weight_un()).max(0);
            let at = |s: i64| [b.pos[0] - b.facing[1] * s * 100, b.pos[1] + b.facing[0] * s * 100];
            let feet: Vec<Plant> = [1, -1].into_iter().map(at).map(|a| Plant { cell: [a[0].div_euclid(CELL), a[1].div_euclid(CELL), l.cell[2]], at: [a[0], a[1], b.pos[2]] })
                .filter(|p| b.build.plan == Plan::Biped && ground::firm(world, p.cell) && !ground::firm(world, [p.cell[0], p.cell[1], p.cell[2] + 1])).collect();
            match &feet[..] {
                [] => parts.push((l.cell, f)),
                [p] => sole(b, world, p, f, &mut parts),
                [p, q, ..] => { sole(b, world, p, f - f / 2, &mut parts); sole(b, world, q, f / 2, &mut parts) }
            }
            for (c, f) in parts.drain(..) { *ticks.entry((c, l.tick)).or_insert(0i64) += f }
        }
        let mut hard = std::collections::BTreeMap::new();
        for ((c, _), f) in ticks { let most = hard.entry(c).or_insert(0); *most = f.max(*most) }
        let mut all = loads(&self.list, world);
        all.extend(hard);
        all
    }

    /// Writes the bodies' weight on the cells under them into
    /// `world.body_loads` for the next `Sim::step`'s structure check,
    /// rebuilt from the bodies' own state (so a copy imported from a
    /// checkpoint, with its bodies, writes the same). Call it before
    /// **every** `Sim::step`: the step clears the map after its structure
    /// check, and the check runs only every `Sim::structure_every` ticks,
    /// on that tick's loads. A landing's force is over in less than a tick, so it is written
    /// for as many ticks as there are between two checks: one sees it ([`land::Landing::until`]). Cells
    /// outside the box or in bricks not resident are left out.
    pub fn write_loads(&self, world: &mut fv_core::world::World) {
        let (nx, ny, nz) = (world.nx as i64, world.ny as i64, world.nz as i64);
        let mut map = std::collections::BTreeMap::new();
        for (c, f) in self.pressing(world) {
            if f == 0 || c[0] < 0 || c[1] < 0 || c[2] < 0 || c[0] >= nx || c[1] >= ny || c[2] >= nz { continue }
            let c = c.map(|v| v as usize);
            if world.try_idx(c[0], c[1], c[2]).is_some() { *map.entry(c).or_insert(0) += f }
        }
        world.body_loads = map;
    }

    /// One tick for every body, after the world's tick. Returns what came of
    /// what each body was doing, in body order.
    pub fn step(&mut self, sim: &mut Sim) -> Vec<(u64, Outcome)> {
        let mut out = std::mem::take(&mut self.pending);
        if !self.list.is_empty() { fresh_cells(sim) }
        let tick = sim.world.tick;
        // Each body's store after `basal`: what it falls by over the rest
        // of the tick (joint acts included) is the tick's activity A (`tee`).
        let mut marks = Vec::with_capacity(self.list.len());
        let mut now = Vec::new();
        for b in self.list.iter_mut() {
            b.drawn = Drawn(b.drawn.0.filter(|d| d.new).map(|d| DrawnAt { new: false, ..d }));
            eat::digest(b);
            basal(b);
            // The breath before anything it does this tick, so what it does
            // is done at the weight it then has; and before its skin sheds
            // heat, which the breath carries off too (`give_heat`, below).
            if its_second(b.id, tick) { breath::take_up_water(b); let air = air_cells(b, sim); let burnt = breath::breathe(b, sim, &air); if b.dries { water::lose(b, sim, burnt, &air); urine::kidneys(b, sim, &mut self.wetted, &mut self.soaked_q, &mut self.pours) } graze::lets_go(b, sim, &mut self.soaked_q, &mut self.pours) }
            // (With `eyes` off it sees all there is.)
            if self.eyes { sight::look(b, sim) } else if b.light != sight::BRIGHT || b.seen != Default::default() || b.stumbles > 0 {
                sight::sees_by(b, sight::BRIGHT);
                (b.seen, b.stumbles) = (Default::default(), 0);
            }
            b.stumbles = sight::stumbling(b);
            if b.landed.is_some_and(|l| !(l.tick..l.until).contains(&tick)) { b.landed = None }
            marks.push(b.store);
            // Walking and climbing are paid tick by tick: a tick the store
            // can't pay for doesn't happen (see below).
            let snap = matches!(b.mode, Mode::Walk { .. } | Mode::Climb(_)).then(|| b.clone());
            let heat0 = b.heat;
            let o = match b.mode.clone() {
                Mode::Stand => { if b.feet.iter().any(|f| f.is_none()) { walk::stand_feet(b, &sim.world) } support_check(b, &sim.world) }
                // (The ground went as it turned on the spot.)
                Mode::Walk { .. } if b.toward.is_some() && !supported(b, &sim.world) => { b.turn = 0; b.lift_feet(); b.mode = Mode::Fall { from_z: b.pos[2] }; None }
                // (Braked, `Body::next`: slow enough now to stop within its grip.)
                Mode::Walk { .. } if b.next.is_some() && b.toward.is_none() && walk::stops_at(b).is_none() => { walk::stop(b, &sim.world); None }
                Mode::Walk { goal, speed } => walk::step(b, &sim.world, goal, speed),
                Mode::Fall { from_z } => fall::step(b, &sim.world, from_z),
                Mode::Lie { ticks } => {
                    if !supported(b, &sim.world) { b.mode = Mode::Fall { from_z: b.pos[2] }; None }
                    // (Too weak to: `wounds`.)
                    // (Or with a leg that doesn't bear it.)
                    else if b.faint != wounds::Faint::No || !b.wounds.bears_weight() { None }
                    // (Its mind hasn't chosen to: `Body::can_rise`.)
                    else if ticks == 0 && b.rise == Rise::Chosen { None }
                    else if ticks == 0 { if b.rise == Rise::Asked { b.rise = Rise::Chosen } walk::stand_feet(b, &sim.world); b.mode = Mode::Stand; Some(Outcome::Up) } else { b.mode = Mode::Lie { ticks: ticks - 1 }; None }
                }
                Mode::Climb(_) => climb::step_sim(b, sim),
                Mode::Eat(e) => {
                    if supported(b, &sim.world) { eat::step(b, e, &sim.world.subs, self.month.0) } else {
                        // The ground went: it falls, food in hand.
                        out.push((b.id, Outcome::Interrupted));
                        let ate = eat::stop(b);
                        b.lift_feet();
                        b.mode = Mode::Fall { from_z: b.pos[2] };
                        ate
                    }
                }
                Mode::Take(t) => {
                    if supported(b, &sim.world) { eat::take_step(b, t, sim) } else {
                        // The ground went: it falls, with whatever is in hand.
                        out.push((b.id, Outcome::Interrupted));
                        let took = eat::stop_take(b);
                        b.lift_feet();
                        b.mode = Mode::Fall { from_z: b.pos[2] };
                        took
                    }
                }
                Mode::Drink(d) => {
                    if supported(b, &sim.world) { drink::step(b, d, sim) } else {
                        out.push((b.id, Outcome::Interrupted));
                        let had = drink::stop(b);
                        b.lift_feet();
                        b.mode = Mode::Fall { from_z: b.pos[2] };
                        had
                    }
                }
                Mode::Graze(g) => {
                    if supported(b, &sim.world) { graze::step(b, g, sim, self.month.0) } else {
                        out.push((b.id, Outcome::Interrupted));
                        let had = graze::stop(b);
                        b.lift_feet();
                        b.mode = Mode::Fall { from_z: b.pos[2] };
                        had
                    }
                }
                // Joint acts run below, a pair at a time.
                Mode::Joint(_) => None,
                Mode::Posture(_) => wild::step(b, &sim.world).map(|o| if b.faint == wounds::Faint::Down && matches!(o, Outcome::Posed(_)) { Outcome::Down } else { o }),
                Mode::Rest(_) => rest::step(b, sim),
                Mode::Pounce(_) => wild::pounce_step(b, &sim.world),
                Mode::Fly(_) => fly::step(b, &sim.world),
                Mode::Collapse(_) => collapse::step(b, &sim.world).map(|o| match b.faint {
                    wounds::Faint::Dying => o,
                    wounds::Faint::Down => Outcome::Down,
                    // (It tripped: `sight`.)
                    wounds::Faint::No => {
                        match b.rise { Rise::ByItself if !b.wounds.bears_weight() => {} Rise::ByItself => now.push((b.id, Act::Stand)), Rise::Asked => b.rise = Rise::Chosen, Rise::Chosen => {} }
                        Outcome::Fell { drop: 0, speed: 0, harm: 0 }
                    }
                }),
            };
            let o = match snap {
                Some(s) if b.store < 0 => {
                    // The muscles can't spend what they don't have: undo the
                    // tick. A walker stops; a climber's grip fails.
                    *b = s;
                    if matches!(b.mode, Mode::Climb(_)) {
                        b.feet = [None, None];
                        b.mode = Mode::Fall { from_z: b.pos[2] };
                        Some(Outcome::Slipped { caught: false })
                    } else {
                        // (That is the end of what it was braking or turning for, too.)
                        walk::stop(b, &sim.world);
                        b.next = None;
                        Some(Outcome::Exhausted)
                    }
                }
                _ => o,
            };
            // A landing's heat goes into the cells under the body at once, all that the ground took of it (`land`) and
            // never less than `IMPACT_GROUND_PERMILLE`; the rest leaves with the body's own (`give_heat`). (Its force
            // stays on the ground till the engine has looked at its joints once.)
            if let Some(l) = b.landed.as_mut().filter(|l| l.tick == tick) {
                l.until = tick + sim.structure_every.clamp(1, land::KEPT);
                let q = (b.heat - heat0).max(0);
                l.ground = l.ground.min((q / Q_PER_UJ) as i64);
                let uj = l.ground.max((q * IMPACT_GROUND_PERMILLE / 1000 / Q_PER_UJ) as i64);
                let cells = ground_cells(b, sim);
                spread(b, sim, &cells, uj);
            }
            // What the water it falls through took of its motion is heat in that water.
            else if matches!(b.mode, Mode::Fall { .. }) && b.heat > heat0 {
                let c = b.feet_cell();
                if fall::wet(b, &sim.world) > CELL && heat_route(sim, c).is_some() { spread(b, sim, &[c], ((b.heat - heat0) / Q_PER_UJ) as i64) }
            }
            if let Some(o) = o { out.push((b.id, o)) }
            // It has braked (or come up against something): now what it was told.
            if b.next.is_some() {
                match b.mode {
                    Mode::Walk { .. } => {}
                    Mode::Stand => {
                        out.retain(|x| x.0 != b.id || x.1 != Outcome::Arrived);
                        now.extend(b.next.take().map(|a| (b.id, a)));
                    }
                    // (It fell, and won't do it.)
                    _ => { (b.next, b.toward) = (None, None); out.push((b.id, Outcome::Interrupted)) }
                }
            }
            // A falling body has no foot down (a quadruped's fore pair too).
            if matches!(b.mode, Mode::Fall { .. }) { b.fore = [None, None] }
            if its_second(b.id, tick) { let air = air_cells(b, sim); give_heat(b, sim, &air) }
        }
        for (id, act) in now { if let Some(o) = self.act(id, act, sim) { out.push((id, o)) } }
        out.extend(joint::step_all(&mut self.list, &sim.world));
        self.bleeding(sim, &mut out);
        for (b, s0) in self.list.iter_mut().zip(marks) { tee::fold(b, s0 - b.store) }
        out.sort_by_key(|o| o.0);
        self.loads = loads(&self.list, &sim.world);
        for b in self.list.iter_mut() { b.twigs.clear() }
        // All are where they are: the air makes way for them (`air`; switched off, it comes back).
        air::settle(if self.airs { &self.list } else { &[] }, sim);
        out
    }
}

/// Resting metabolism: the store warms the body by `tee::resting_q` a
/// tick (BMR, [`Body::basal_q`], plus N' and protected costs, `tee`). An
/// empty store draws on the stomach directly; with both empty what's left
/// is burnt and the tick is counted as starving.
fn basal(b: &mut Body) {
    let basal = tee::resting_q(b);
    if b.store < basal {
        let d = (basal - b.store.max(0)).min(b.stomach).max(0);
        breath::digest(b, d);
    }
    let q = b.store.clamp(0, basal);
    b.burn(q);
    if q < basal { b.starving += 1 }
}

/// Whether the body has something under it: the cell under its soles, or
/// a planted foot's cell, holds matter to stand on, or a twig it was found to stand on.
pub fn supported(b: &Body, w: &fv_core::world::World) -> bool {
    let c = b.feet_cell();
    ground::solid(w, [c[0], c[1], c[2] - 1]) || b.plants().any(|f| ground::solid(w, f.cell) || b.twigs.iter().any(|t| t.0 == f.cell && t.1))
}

/// A standing body whose footing has gone (burnt, broken, fallen away)
/// falls.
fn support_check(b: &mut Body, w: &fv_core::world::World) -> Option<Outcome> {
    if supported(b, w) {
        // On nothing but the tips of the grass (as a world saved before 29 Dec 2026 may have it), it lets itself down
        // to the ground that grows on.
        let c = b.feet_cell();
        let tips = [c[0], c[1], c[2] - 1];
        if b.build.wing().is_none() && ground::rooted(w, tips) && !b.plants().any(|f| ground::holds(b, w, f.cell)) {
            if let Some(z) = ground::bed(w, c[0], c[1], tips[2], 0) { b.lift(ground::top_um(z) - b.pos[2]); walk::stand_feet(b, w) }
        }
        return None
    }
    b.lift_feet();
    b.mode = Mode::Fall { from_z: b.pos[2] };
    None
}

/// How a cell takes a body's heat ([`heat_route`]).
#[derive(Copy, Clone, PartialEq, Eq)]
enum Route {
    /// Written into resident cell `i` at once.
    Cell(usize),
    /// Scheduled as a `Command::Heat` for the levels to route.
    Levels,
}

/// Writes cell `at`, its gas as it was, between ticks, wherever it is: also in
/// ground held coarse, or too far from anybody to be loaded, whose solids the
/// world keeps all the same ([`Sim::edit_kept`]; written into a coarse brick's fine
/// cells, what changed would be lost to the books). The caller books it.
pub(crate) fn write_cell(sim: &mut Sim, at: [i64; 3], new: fv_core::cell::Cell) {
    let (x, y, z) = (at[0] as usize, at[1] as usize, at[2] as usize);
    if sim.levels.is_none() { return sim.world.set(x, y, z, new) }
    let solid = |c: &fv_core::cell::Cell| c.substance != fv_core::substance::NONE && c.solid_mass().0 > 0;
    // (As `Sim::place`: Rapier's ground is built again where solid comes or goes.)
    if solid(&new) || solid(sim.world.get(x, y, z)) { sim.bodies.dirty = true }
    sim.edit_kept(|w, _| w.set(x, y, z, new));
}

/// How cell `c` takes heat, if it can (see [`heat_cell`]):
///
/// - a resident cell of a dense box, or of a refined brick: at once;
/// - a cell of a coarse brick (the generated valley's levels: its air is
///   held at 40 cm, and its fine cells' gas is a copy the books don't
///   count), resident or not, if the levels track its brick or can (a
///   generated world's levels track any brick on demand): through the
///   levels;
/// - anything else (outside the box; a dense box's brick not resident):
///   it can't.
fn heat_route(sim: &Sim, c: [i64; 3]) -> Option<Route> {
    let w = &sim.world;
    if !w.inside(c[0], c[1], c[2]) { return None }
    let i = w.try_idx(c[0] as usize, c[1] as usize, c[2] as usize);
    if let Some(l) = sim.levels.as_ref() {
        let b = fv_core::world::B as i64;
        let k = [(c[0] / b) as i32, (c[1] / b) as i32, (c[2] / b) as i32];
        if l.is_coarse_key(k) && (i.is_some() || l.slot_of(k).is_some() || l.gen.is_some()) { return Some(Route::Levels) }
    }
    i.map(Route::Cell)
}

/// Add `uj` µJ to cell `c` (to its surface store: an air cell's gas, a
/// solid's skin), booked as command input. Only for a cell
/// [`heat_route`] routes (the caller has checked).
///
/// A puddle in an air cell is its surface store, but when the puddle holds
/// less heat a kelvin than the cell's air, the air takes it, and passes it
/// on to the water at the engine's own rate: a puddle dried to a film of a
/// milligram or two can't take the ~6 J a person's air share gives a cell
/// (bug 114: 1.4 mg went from 100 °C to 1 093 °C liquid). Either way the
/// store warmed holds at least half the cell's heat capacity.
///
/// A resident cell of a dense box or a refined brick is written at once,
/// waking its brick. A cell of a coarse brick takes it as a player's flame
/// does: a `Command::Heat` for the next tick, which the levels put in its
/// coarse cell and book in the step's command phase (not now, between
/// ticks: the coarse register is cleared when the next coarse step
/// starts). That holds for a cell whose brick isn't resident too (a
/// generated valley no one has touched around the body): the levels track
/// it, and the air there is warmed.
fn heat_cell(sim: &mut Sim, c: [i64; 3], uj: i64) {
    let i = match heat_route(sim, c) {
        Some(Route::Cell(i)) => i,
        Some(Route::Levels) => {
            let command = fv_core::sim::Command::Heat { x: c[0] as u16, y: c[1] as u16, z: c[2] as u16, energy: fv_core::units::Energy(uj) };
            sim.schedule(fv_core::sim::Scheduled { tick: sim.world.tick, peer: BODY_PEER, seq: 0, command });
            return
        }
        None => unreachable!("heat for a cell that can't take it"),
    };
    let w = &mut sim.world;
    w.sleep.touch(i / fv_core::world::BRICK_CELLS);
    // As `World::get_mut` does, without cloning the substance table.
    let cell = &mut w.cells[i];
    let store = if cell.open_water() && cell.gas_capacity() > cell.solid_capacity(&w.subs) { &mut cell.energy } else { cell.surface_store(&w.subs) };
    *store += fv_core::units::Energy(uj);
    sim.books.commands += uj as i128;
}

/// The peer the bodies' scheduled heat goes under: after every player's
/// commands of the tick, in the order the bodies gave it.
const BODY_PEER: u16 = u16::MAX;

/// How far around its soles' column a body's heat reaches, µm (to the
/// columns within it: 3×3 at 10 cm cells), and how high the air over a
/// lying body it warms is.
pub const HEAT_AROUND: i64 = 100_000;
pub const LYING_HIGH: i64 = 300_000;

/// The solid cells under the body that can take heat ([`heat_route`]): the columns within
/// [`HEAT_AROUND`] of its soles' column, one row down (what its feet, or
/// its side when lying, press on).
fn ground_cells(b: &Body, sim: &Sim) -> Vec<[i64; 3]> {
    let w = &sim.world;
    let c = b.feet_cell();
    let r = cells_floor(HEAT_AROUND);
    let mut v = Vec::new();
    for dy in -r..=r { for dx in -r..=r {
        let g = [c[0] + dx, c[1] + dy, c[2] - 1];
        if heat_route(sim, g).is_some() && ground::solid(w, g) { v.push(g) }
    } }
    v
}

/// The open air cells around the body that can take heat ([`heat_route`]): standing, the columns
/// within [`HEAT_AROUND`] of its soles' column from the soles to the top of
/// its head; lying, a body's length along its heading, as wide and
/// [`LYING_HIGH`] high.
fn air_cells(b: &Body, sim: &Sim) -> Vec<[i64; 3]> {
    let c = b.feet_cell();
    let r = cells_floor(HEAT_AROUND);
    let (along, across, h) = if matches!(b.mode, Mode::Lie { .. }) || rest::lying(b) {
        let half = cells_floor(b.build.height / 2);
        let high = cells_ceil(LYING_HIGH);
        if b.facing[0].abs() >= b.facing[1].abs() { ([-half, half], [-r, r], high) } else { ([-r, r], [-half, half], high) }
    } else { ([-r, r], [-r, r], b.build.rows()) };
    let mut v = Vec::new();
    for z in c[2]..c[2] + h { for dy in across[0]..=across[1] { for dx in along[0]..=along[1] {
        let a = [c[0] + dx, c[1] + dy, z];
        if open_air(sim, a) { v.push(a) }
    } } }
    v
}

/// Whether cell `a` is open air that can take a body's heat.
fn open_air(sim: &Sim, a: [i64; 3]) -> bool {
    heat_route(sim, a).is_some() && sim.world.get(a[0] as usize, a[1] as usize, a[2] as usize).substance == fv_core::substance::NONE
}

/// Give `uj` µJ out over `cells`, evenly to the µJ (the first cells take
/// the remainder, one each), booked as the body's `given`.
fn spread(b: &mut Body, sim: &mut Sim, cells: &[[i64; 3]], uj: i64) {
    let each = vec![1; cells.len()];
    spread_by(b, sim, cells, &each, uj)
}

/// [`spread`] by how much each cell counts for (`by`, all over 0).
fn spread_by(b: &mut Body, sim: &mut Sim, cells: &[[i64; 3]], by: &[i64], uj: i64) {
    if cells.is_empty() || uj <= 0 { return }
    let all: i128 = by.iter().map(|v| *v as i128).sum();
    let part = |k: usize| (uj as i128 * by[k] as i128 / all) as i64;
    let rest = uj - (0..cells.len()).map(part).sum::<i64>();
    for (k, &c) in cells.iter().enumerate() {
        let e = part(k) + if (k as i64) < rest { 1 } else { 0 };
        if e > 0 { heat_cell(sim, c, e) }
    }
    b.heat -= q_of_uj(uj);
    b.given += q_of_uj(uj);
}

/// The body's heat to the world, at the rate [`HEAT_UJ_BASE`] and
/// [`HEAT_TAU`] set (whole µJ; the rest stays in the body): a [`GROUND_SHARE`] through the feet
/// into the cells under them, the rest into the air around it, from feet
/// to head, spread evenly through it (by each cell's room for air: those the
/// body itself fills hold little, `air`). No cell to take it: the body keeps it.
/// With [`Body::dries`], a person sweats off what of it can't leave dry (`water`).
fn give_heat(b: &mut Body, sim: &mut Sim, air: &[[i64; 3]]) {
    let held = (b.heat / Q_PER_UJ) as i64;
    let uj = held.min(HEAT_UJ_BASE + held / HEAT_TAU);
    if uj <= 0 { return }
    let ground = if matches!(b.mode, Mode::Fall { .. } | Mode::Climb(_) | Mode::Joint(joint::Joint { role: joint::Role::Carried, .. })) || wild::flying(b) { Vec::new() } else { ground_cells(b, sim) };
    let to_ground = if ground.is_empty() { 0 } else if air.is_empty() { uj } else { uj / GROUND_SHARE };
    spread(b, sim, &ground, to_ground);
    let to_air = if b.dries { water::sweats(b, sim, uj - to_ground, air) } else { uj - to_ground };
    let rooms: Vec<i64> = air.iter().map(|a| sim.world.get(a[0] as usize, a[1] as usize, a[2] as usize).gas_volume_ml(&sim.world.subs).max(1)).collect();
    spread_by(b, sim, air, &rooms, to_air.min((b.heat / Q_PER_UJ) as i64));
}

/// Each body's weight on the cells under its feet, µN, summed per cell
/// and sorted by cell.
///
/// - **Standing** (not moving): its weight (and whatever it carries) split
///   over its planted feet by their shares (a person ½ each; a quadruped
///   `Quad::fore_share` each fore, the rest over the hind pair), to the µN
///   with the remainder to the first feet in order: every tick sums to
///   exactly the weight.
/// - **Moving: load peaks** (R2 Q1; locomotion-body-plans.md §5.2). Each
///   foot's vertical force over its stance is a half-sine,
///   `F(s) = (π/2)·share·W/β · sin(π·s/β)`, so over a stride it averages
///   `share·W` and all feet together average `W`. Each tick books every
///   stance foot's *mean* force over the stretch of stride `Δ` the tick
///   covered: `share·W·(cos(π·a/β) − cos(π·b/β)) / (2Δ)` for the stretch
///   `[a, b]` of it inside the stance (an integer cosine table, [`cos_pi`]).
///   Those telescope, so a stride's ticks sum to exactly what the half-sine
///   gives: the stride average is `W` to rounding (a few µN), while a tick
///   can carry ~1.1–1.5 W walking and ~2–3 W running, and **nothing in a
///   flight phase** (no foot down: the body is ballistic for that moment;
///   the cells feel it as the bigger peaks either side). A stance foot with
///   no plant (over a gap) gives its share to the planted stance foot
///   bearing most; with none, to the cell under the soles.
/// - **Lying** in a settled posture (`wild`): its weight over the cells
///   under its body, evenly, to the µN. A person settled kneeling, sitting
///   or lying (`rest`): over the cells under its knees, shins, feet,
///   buttocks, back or head by their shares, each over a patch 10 cm across
///   whatever the cells' size, to the µN. So does one who has fallen.
/// - **A person's foot** presses on the cells its sole covers ([`sole`]); an animal's or a bird's, smaller than a cell,
///   on the one it is on.
/// - Falling, carried and leaping bodies book nothing; a climber books its holds
///   (`climb::loads`).
///
/// For far bodies (WO26's point tier) [`far_load`] books the weight on one
/// cell instead: the same stride average, no peaks.
pub fn loads(list: &[Body], world: &fv_core::world::World) -> Vec<([i64; 3], i64)> {
    let mut v: Vec<([i64; 3], i64)> = Vec::new();
    for b in list {
        if matches!(b.mode, Mode::Fall { .. }) || joint::carried(b) || wild::flying(b) { continue }
        if matches!(b.mode, Mode::Collapse(_)) { collapse::loads(b, b.weight_un(), &mut v); continue }
        // A climber's weight is on its holds (climb::loads).
        if let Mode::Climb(c) = &b.mode { v.extend(climb::loads(c)); continue }
        let w = b.weight_un() + joint::borne(list, b);
        let under = { let c = b.feet_cell(); [c[0], c[1], c[2] - 1] };
        // A bird's take-off push: the weight and the push on its feet.
        if matches!(&b.mode, Mode::Fly(f) if f.stage == fly::Stage::Push) {
            let f = fly::push_force(b) + joint::borne(list, b);
            let feet: Vec<Plant> = b.plants().copied().collect();
            if feet.is_empty() { v.push((under, f)); continue }
            let n = feet.len() as i64;
            for (k, p) in feet.iter().enumerate() { v.push((p.cell, f / n + if (k as i64) < f % n { 1 } else { 0 })) }
            continue;
        }
        let moving = b.vel[0] != 0 || b.vel[1] != 0 || matches!(b.mode, Mode::Walk { .. }) && walk::sweep(b) > 0;
        // Lying settled: the weight on the ground under the body (`wild`).
        if let Mode::Posture(p) = &b.mode { if p.posture.lying() && p.settled() { wild::lying_loads(p, w, under, &mut v); continue } }
        // A person kneeling, sitting or lying settled: on the ground under it (`rest`).
        if let Mode::Rest(r) = &b.mode { if rest::loads(r, w, under, world, &mut v) { continue } }
        let c = walk::contacts(b);
        if !moving {
            let feet: Vec<(Plant, i64)> = (0..4).filter_map(|k| c.plants[k].map(|p| (p, c.share[k]))).collect();
            // (Fallen, or with nothing under either foot.)
            if feet.is_empty() { rest::press(world, under, w, &mut v); continue }
            let total: i64 = feet.iter().map(|f| f.1).sum();
            let parts: Vec<i64> = feet.iter().map(|f| (w as i128 * f.1 as i128 / total as i128) as i64).collect();
            let rem = w - parts.iter().sum::<i64>();
            for (k, (f, p)) in feet.iter().zip(&parts).enumerate() { sole(b, world, &f.0, p + if (k as i64) < rem { 1 } else { 0 }, &mut v) }
            continue;
        }
        let mut force = [0i64; 4];
        for k in 0..4 { force[k] = stance_force(w, &c, k) }
        let lost: i64 = (0..4).filter(|&k| c.plants[k].is_none()).map(|k| force[k]).sum();
        let mut best: Option<usize> = None;
        for k in 0..4 {
            if c.plants[k].is_some() && force[k] > 0 && best.is_none_or(|j| force[k] > force[j]) { best = Some(k) }
        }
        for k in 0..4 { if let (Some(p), true) = (c.plants[k], force[k] > 0) { sole(b, world, &p, force[k] + if best == Some(k) { lost } else { 0 }, &mut v) } }
        if best.is_none() && lost > 0 { v.push((under, lost)) }
    }
    v.sort();
    let mut out: Vec<([i64; 3], i64)> = Vec::new();
    for (c, f) in v { match out.last_mut() { Some(l) if l.0 == c => l.1 += f, _ => out.push((c, f)) } }
    out
}

/// `f` µN of a foot planted at `p`: over the cells its sole covers, by how much of it is on each. A person's sole is a
/// box [`land::FOOT`] of their stature, lying the way they face, its middle on the plant \[approx\]; what of it is over
/// an edge or against a step bears nothing. To the µN, the remainder on the plant's own cell.
pub fn sole(b: &Body, w: &fv_core::world::World, p: &Plant, f: i64, out: &mut Vec<([i64; 3], i64)>) {
    if b.build.plan != Plan::Biped { out.push((p.cell, f)); return }
    let on = sole_cells(b, w, p);
    let all: i64 = on.iter().map(|c| c.1).sum();
    let mut left = f;
    for &(c, n) in &on[1..] {
        let part = (f as i128 * n as i128 / all as i128) as i64;
        left -= part;
        if part > 0 { out.push((c, part)) }
    }
    out.push((p.cell, left));
}

/// The cells a person's sole planted at `p` presses on, each with how much of it, by points half a cell apart at most: the
/// plant's own first.
pub fn sole_cells(b: &Body, w: &fv_core::world::World, p: &Plant) -> Vec<([i64; 3], i64)> {
    let [long, wide] = land::FOOT.map(|v| b.build.height * v / 1000);
    let points = |len: i64| (len / (CELL / 2) + 1).max(2);
    let (nl, nw) = (points(long), points(wide));
    let f = b.facing;
    let mut on: Vec<([i64; 3], i64)> = Vec::with_capacity(8);
    on.push((p.cell, 1));
    for i in 0..nl { let a = long * (2 * i + 1 - nl) / (2 * nl); for j in 0..nw {
        let s = wide * (2 * j + 1 - nw) / (2 * nw);
        let c = [(p.at[0] + (f[0] * a - f[1] * s) / 1000).div_euclid(CELL), (p.at[1] + (f[1] * a + f[0] * s) / 1000).div_euclid(CELL), p.cell[2]];
        match on.iter_mut().find(|o| o.0 == c) { Some(o) => o.1 += 1, None => on.push((c, 1)) }
    } }
    let own = on[0];
    on.retain(|&(c, _)| c == own.0 || ground::firm(w, c) && !ground::firm(w, [c[0], c[1], c[2] + 1]));
    on
}

/// The point tier's load (locomotion-body-plans.md §5.3 step 4): a body's
/// whole weight on the cell under its soles, every tick. `None` while it
/// falls, is carried or climbs.
pub fn far_load(list: &[Body], b: &Body) -> Option<([i64; 3], i64)> {
    if matches!(b.mode, Mode::Fall { .. } | Mode::Climb(_) | Mode::Collapse(_)) || joint::carried(b) || wild::flying(b) { return None }
    let c = b.feet_cell();
    Some(([c[0], c[1], c[2] - 1], b.weight_un() + joint::borne(list, b)))
}

/// cos(π·x/`span`) × 2²⁰ for 0 ≤ x ≤ span, from a 65-entry quarter table
/// (π/128 apart), linear between: exact at 0 (2²⁰) and at `span` (−2²⁰).
pub fn cos_pi(x: i64, span: i64) -> i64 {
    const C: [i64; 65] = [
        1048576, 1048260, 1047313, 1045735, 1043527, 1040690, 1037227, 1033138, 1028428, 1023098, 1017151, 1010592, 1003425,
        995652, 987281, 978314, 968758, 958618, 947901, 936614, 924761, 912352, 899394, 885893, 871859, 857300, 842224, 826641,
        810560, 793991, 776944, 759428, 741455, 723036, 704181, 684901, 665210, 645117, 624636, 603779, 582558, 560986, 539076,
        516841, 494295, 471452, 448324, 424926, 401273, 377377, 353255, 328919, 304386, 279669, 254783, 229744, 204567, 179267,
        153858, 128357, 102778, 77138, 51451, 25733, 0,
    ];
    let at = |i: i64| if i <= 64 { C[i as usize] } else { -C[(128 - i) as usize] };
    if span <= 0 { return 1 << 20 }
    let pos = (x.clamp(0, span) as i128 * 128 * 1024 / span as i128) as i64;
    let (i, f) = (pos >> 10, pos & 1023);
    if i >= 128 { return -(1 << 20) }
    at(i) + (at(i + 1) - at(i)) * f / 1024
}

/// Foot `k`'s mean force over the last tick, µN (see [`loads`]), for a body of
/// weight `w` µN: the half-sine of its stance over the stretch of it that went
/// by in the tick. That runs from where the foot was, at the duty factor of
/// then, to where it is, so over a stance the ticks meet end to end and the
/// foot is loaded once with its share of a stride's weight, in a change of gait
/// too.
pub fn stance_force(w: i64, c: &walk::Contacts, k: usize) -> i64 {
    let (share, step) = (c.share[k], c.step);
    if step <= 0 || c.duty <= 0 || share <= 0 { return 0 }
    // (One that came down in the tick starts from its landing.)
    let a = cos_pi((c.u[k] - c.went[k]).max(0), c.duty_was);
    let b = cos_pi(c.u[k], c.duty);
    if b >= a { return 0 }
    (w as i128 * share as i128 * (a - b) as i128 * walk::GAIT_P as i128 / (2_000 * step as i128 * (1 << 20))) as i64
}
