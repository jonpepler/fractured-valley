//! Falling pieces, watched for the moment they land.
//!
//! A landing is read off the motion itself: a corner of the piece that was
//! moving down into the ground no longer is. (Its energy books won't do:
//! the engine rounds a little away every tick of a fall, which sounded as
//! two early knocks, and a block let go in mid-air was taken for one
//! breaking off.) One landing is one event, which holds every blow of the
//! piece's rattling to rest ([`crate::strike`]): the engine's piece comes down
//! and stays, so that is worked out here. What the engine then does with the
//! piece sounds again only if it is more than the rattle already told of.
//!
//! **What it costs is spread out.** How a piece rings and how it will rattle
//! are worked out while it falls, so much a tick ([`WORK_A_TICK`]) and no
//! more. The fall says when and how it will touch ([`foresee`]); if it then
//! lands otherwise, that work is thrown away and the first blow is worked out
//! there and then, the rest of the rattle in the ticks it lasts, ahead of when
//! it is heard. A piece that lands before its ringing is known rings with
//! what of it has been found. When many land at once the hardest blows go first,
//! and those there is no room for sound a tick or two late, under the louder
//! ones' noise. The budget is a count of steps, never a clock, so all this is
//! the same on every machine.

use crate::event::{Event, Kind};
use crate::ground::Ground;
use crate::material::{self, Material};
use crate::modes::{Lump, Making, Ring, H, MAX_CELLS};
use crate::strike::{Fall, Landing, SETTLED};
use fv_core::bodies::{Bodies, Piece, Pose, Vector};
use fv_core::sim::Sim;
use fv_core::substance::{self, Substance};
use rustc_hash::FxHashMap;
use std::rc::Rc;

/// A corner this near the ground, m, may have just struck it (a tick's
/// rebound at a tenth of 6 m/s).
const NEAR: f64 = 0.03;

/// Work on falling pieces in one tick, in steps of the kind the inner loops
/// make (about half a nanosecond each on the machine this was measured on).
pub const WORK_A_TICK: i64 = 500_000;
/// Rattles followed past their first blow at once: when more pieces than this
/// land together each hides the others' rattle.
pub const RATTLES: usize = 2;
/// Ticks a landing may sound late for want of room before it is let go.
const LATE: u64 = 3;
/// How far ahead a fall is foreseen, steps of 5 cm (4 m).
const FORESEE: usize = 80;

/// How a piece rings, in what it is made of.
type Known = Rc<(Rc<Ring>, Material, u8)>;

/// A piece's ringing: still to be started on, being worked out, none, or known.
enum Voice { Wait, Making(Box<(Making, Material, u8)>), Mute, Rings(Known) }

/// A landing worked out before it happens, and on what footing.
struct Ahead { fall: Fall, on: Ground, landing: Landing }

/// What is remembered of a piece from one tick to the next.
struct Flight { pose: Pose, vel: [f64; 3], spin: [f64; 3], com: [f64; 3], ring: Voice, told: Told, ahead: Option<Box<Ahead>>, /** When to look ahead again. */ look: u64 }

/// A rattle already sounded: until which tick, and its fastest later blow, m/s.
#[derive(Clone, Copy, Default)]
struct Told { until: u64, speed: f64 }

/// A touch seen this tick.
struct Touch { piece: usize, id: u64, tick: u64, on: Ground, at: [i32; 3], seed: u64, fall: Fall, energy: f64 }

/// A rattle whose first blows have sounded, still being worked out.
struct Tail { landing: Landing, from: usize, tick: u64, hit: u8, sub: u8, at: [i32; 3], seed: u64 }

/// Every falling piece, as the ears follow it.
#[derive(Default)]
pub struct Falls {
    pieces: FxHashMap<u64, Flight>,
    /// Piece ids seen last tick (sorted; to tell new pieces).
    seen: Vec<u64>,
    late: Vec<Touch>,
    tails: Vec<Tail>,
    /// Whether the last tick had work to do.
    pub busy: bool,
}

fn v3(v: Vector) -> [f64; 3] { [v.x as f64, v.y as f64, v.z as f64] }
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
const G: f64 = 9.806_65;

/// A piece's cells as the ringing sees them, in the material most of it is.
fn lumps_of(p: &Piece, subs: &[Substance]) -> Option<(Vec<Lump>, Material, u8)> {
    let mut by: [i64; 256] = [0; 256];
    let (mut dry, mut wet) = (0i64, 0i64);
    for (_, c) in &p.cells { by[c.substance as usize] += c.solid_mass().0; dry += c.solid_mass().0; wet += c.water.0 + c.ice.0 }
    let own = (1..256).max_by_key(|&s| (by[s], 256 - s))? as u8;
    // (A clump of leaves or grass has nothing in it to ring.)
    if by[own as usize] <= 0 || matches!(own, substance::GRASS | substance::LEAVES | substance::MOSS) { return None }
    let m = material::of(own, subs, (wet as i128 * 1000 / dry.max(1) as i128) as i64);
    // Leaves and grass that come down with it don't ring: the rest carries their
    // weight. Anything else counts by its own.
    let plant = |c: &fv_core::cell::Cell| matches!(c.substance, substance::GRASS | substance::LEAVES | substance::MOSS);
    let firm: i64 = p.cells.iter().filter(|(_, c)| !plant(c)).map(|(_, c)| c.solid_mass().0).sum();
    let more = dry as f64 / firm.max(1) as f64;
    Some((p.cells.iter().filter(|(_, c)| c.solid_mass().0 > 0 && !plant(c)).map(|(at, c)| Lump { at: *at, fill: (material::fill(c, own, subs) * more).min(1.0) }).collect(), m, own))
}

fn start(p: &Piece, subs: &[Substance]) -> Voice {
    lumps_of(p, subs).and_then(|(l, m, own)| Some(Voice::Making(Box::new((Making::new(&l, [H; 3], &m, MAX_CELLS)?, m, own))))).unwrap_or(Voice::Mute)
}

/// The floor under the box (soil, as the box's sides go on).
const FLOOR: [usize; 3] = [usize::MAX; 3];

/// The first solid's top under a point, m, and its cell.
fn ground_under(sim: &Sim, at: [f64; 3]) -> Option<(f64, [usize; 3])> {
    let w = &sim.world;
    let c = Bodies::cell_of([at[0] as f32, at[1] as f32, (at[2] + 0.05) as f32]);
    for z in (c[2].saturating_sub(1)..=c[2]).rev() {
        if !w.inside(c[0] as i64, c[1] as i64, z as i64) { continue }
        let q = &w.cells[w.try_idx(c[0], c[1], z)?];
        if q.substance != substance::NONE && q.solid_mass().0 > 0 && !q.permeable(&w.subs) { return Some(((z + 1) as f64 * H, [c[0], c[1], z])) }
    }
    // The floor under the box.
    (c[2] == 0).then_some((0.0, FLOOR))
}

/// What a thing coming down there meets.
fn ground_at(sim: &Sim, at: [usize; 3]) -> Ground { if at == FLOOR { Ground::soil(&sim.world.subs, 150) } else { Ground::at(sim, at) } }

/// How fast something falling at `vz`, m/s, is once it is `dz` lower.
fn fell(vz: f64, dz: f64) -> f64 { let v2 = 2.0 * G * dz.max(0.0); (if vz > 0.0 { vz * vz + v2 } else { v2 }).sqrt() }

/// The world's axes as the piece's own frame sees them: row `a` is the piece's
/// axis `a` out in the world.
fn axes(pose: &Pose) -> [[f64; 3]; 3] {
    let o = v3(*pose * Vector::ZERO);
    core::array::from_fn(|a| { let mut e = [0.0f32; 3]; e[a] = 1.0; let p = v3(*pose * Vector::new(e[0], e[1], e[2])); core::array::from_fn(|k| p[k] - o[k]) })
}

/// `v` turned by the spin `w` for a short time `s` (its sine and cosine to
/// the square of the angle, brought back to its length).
fn turned(v: [f64; 3], w: [f64; 3], s: f64) -> [f64; 3] {
    let c = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let one = c(w, v);
    let two = c(w, one);
    let u: [f64; 3] = core::array::from_fn(|a| v[a] + one[a] * s + two[a] * s * s / 2.0);
    let (l, m) = (dot(v, v).sqrt(), dot(u, u).sqrt());
    if m > 0.0 { u.map(|x| x * l / m) } else { u }
}

/// Where and how a piece now falling freely will come down, followed 5 cm at
/// a time. `None` if it won't soon, or can't be said.
fn foresee(sim: &Sim, f: &Flight, ring: &Ring) -> Option<(Fall, Ground, u64)> {
    let mut ax = axes(&f.pose);
    let spinning = dot(f.spin, f.spin) > 0.0;
    let mut t = 0.0;
    for _ in 0..FORESEE {
        let fast = (f.vel[2] - G * t).abs();
        let dt = (0.05 / fast.max(1.0)).min(if spinning { 0.0125 } else { 0.05 });
        t += dt;
        if spinning { for a in ax.iter_mut() { *a = turned(*a, f.spin, dt) } }
        let com = [f.com[0] + f.vel[0] * t, f.com[1] + f.vel[1] * t, f.com[2] + f.vel[2] * t - G * t * t / 2.0];
        // The lowest corner over its own ground.
        let mut low: Option<(f64, [usize; 3], [f64; 3], f64)> = None;
        for n in &ring.nodes {
            let r: [f64; 3] = core::array::from_fn(|a| n[a] - ring.com[a]);
            let p: [f64; 3] = core::array::from_fn(|k| com[k] + r[0] * ax[0][k] + r[1] * ax[1][k] + r[2] * ax[2][k]);
            if p[2] > com[2] && ring.nodes.len() > 8 { continue }
            let Some((top, what)) = ground_under(sim, p) else { continue };
            if low.is_none_or(|l| p[2] - top < l.0) { low = Some((p[2] - top, what, p, top)) }
        }
        let Some((over, hit, p, top)) = low.filter(|l| l.0 <= 0.0) else { continue };
        let up: [f64; 3] = core::array::from_fn(|a| ax[a][2]);
        let spin: [f64; 3] = core::array::from_fn(|a| dot(ax[a], f.spin));
        return Some((Fall { up, speed: fell(-f.vel[2], f.com[2] - (com[2] - over)), spin, grass: false, rattle: true }, ground_at(sim, hit), place_seed(sim, p, top)));
    }
    None
}

/// Whether what was foreseen is what came, as near as an ear could tell.
fn as_foreseen(a: &Ahead, t: &Touch, reach: f64) -> bool {
    let (f, g) = (&a.fall, &t.fall);
    let apart: f64 = (0..3).map(|k| (f.up[k] - g.up[k]) * (f.up[k] - g.up[k])).sum::<f64>().sqrt();
    let spun: f64 = (0..3).map(|k| (f.spin[k] - g.spin[k]) * (f.spin[k] - g.spin[k])).sum::<f64>().sqrt();
    a.on.like(&t.on) && (f.speed - g.speed).abs() < 0.04 * g.speed && apart < 0.02 && spun * reach < 0.05 * g.speed
}

/// The number that is a spot of ground's own: its bumps belong to the place,
/// whenever it is struck.
fn place_seed(sim: &Sim, at: [f64; 3], top: f64) -> u64 {
    let c = Bodies::cell_of([at[0] as f32, at[1] as f32, top as f32]);
    fv_core::rng::hash(sim.world.seed, c[0] as u64, c[1] as u64, c[2] as u64)
}

/// The number that is a piece's own, for its crookedness.
fn own_seed(sim: &Sim, id: u64) -> u64 { fv_core::rng::hash(sim.world.seed, id, 0x7069_6563, 0) }

impl Falls {
    /// Whether nothing is falling, nor still to be heard of.
    pub fn is_empty(&self) -> bool { self.pieces.is_empty() && self.late.is_empty() && self.tails.is_empty() }

    /// Whether this piece was here last tick.
    pub fn knows(&self, id: u64) -> bool { self.pieces.contains_key(&id) }

    /// Watch every piece for one tick, and add what sounded to `ev`.
    pub fn tick(&mut self, sim: &Sim, first: bool, ev: &mut Vec<Event>) {
        let w = &sim.world;
        let mut touches: Vec<Touch> = Vec::new();
        let mut now: Vec<u64> = Vec::with_capacity(sim.bodies.pieces.len());
        for (i, p) in sim.bodies.pieces.iter().enumerate() {
            now.push(p.id);
            let body = &sim.bodies.physics.bodies[p.handle];
            let new = Flight { pose: *body.position(), vel: v3(body.linvel()), spin: v3(body.angvel()), com: v3(body.center_of_mass()), ring: Voice::Wait, told: Told::default(), ahead: None, look: 0 };
            let Some(f) = self.pieces.get_mut(&p.id) else { self.pieces.insert(p.id, new); continue };
            if p.asleep.is_none() && !matches!(f.ring, Voice::Mute) { touches.extend(touch(sim, i, p, f, &new)) }
            (f.pose, f.vel, f.spin, f.com) = (new.pose, new.vel, new.spin, new.com);
        }
        // Forget pieces that are gone (settled into the grid). Their rattles
        // go on.
        now.sort_unstable();
        for id in core::mem::take(&mut self.seen) { if now.binary_search(&id).is_err() { self.pieces.remove(&id); } }
        self.seen = now;
        self.busy = false;
        if first { return }

        let mut work = WORK_A_TICK;
        // Landings: the hardest blow first.
        for t in core::mem::take(&mut self.late) { if w.tick - t.tick <= LATE { touches.push(t) } }
        touches.sort_by(|a, b| b.energy.total_cmp(&a.energy).then(a.id.cmp(&b.id)));
        for t in touches { if work > 0 { self.land(sim, t, &mut work, ev) } else { self.late.push(t) } }
        // The rattles going on, kept ahead of when they are heard.
        self.tails.retain_mut(|t| {
            let gone = (w.tick - t.tick) * 50_000;
            t.landing.go(&mut work, (gone + 100_000) as f64 * 1e-6, &mut |_, _, _, _| {});
            // (Told in time for the next tick's sound, or all together.)
            let due = t.landing.hits.get(t.from).is_some_and(|h| (h.after_us as u64) < gone + 50_000);
            if due || t.landing.done() {
                // What there was no time for has gone by unheard.
                while t.landing.hits.get(t.from).is_some_and(|h| (h.after_us as u64) < gone) { t.from += 1 }
                if let Some(s) = t.landing.tell(t.from, gone) { if s.energy() > 0 { ev.push(knock(s, t.hit, t.sub, t.at, t.seed)) } }
                t.from = t.landing.hits.len();
            }
            !t.landing.done()
        });
        // Then what is still falling: how it rings, and how it will land.
        for p in &sim.bodies.pieces {
            if work <= 0 { break }
            let f = self.pieces.get_mut(&p.id).expect("just seen");
            if matches!(f.ring, Voice::Wait) { f.ring = start(p, &w.subs); work -= 200_000 + 300 * p.cells.len() as i64 }
            if let Voice::Making(m) = &mut f.ring {
                if m.0.go(&mut work) { f.ring = Voice::Rings(Rc::new((Rc::new(m.0.ring.clone()), m.1, m.2))) }
            }
        }
        for p in &sim.bodies.pieces {
            if work <= 0 { break }
            let f = self.pieces.get_mut(&p.id).expect("just seen");
            let Voice::Rings(r) = &f.ring else { continue };
            if f.ahead.is_none() && w.tick >= f.look && p.asleep.is_none() && f.vel[2] < 0.0 {
                f.look = w.tick + 10;
                work -= 60 * r.0.nodes.len() as i64;
                if let Some((fall, on, place)) = foresee(sim, f, &r.0) {
                    f.ahead = Landing::new(r.0.clone(), &r.1, &on, fall, own_seed(sim, p.id), place).map(|landing| Box::new(Ahead { fall, on, landing }));
                }
            }
            if let Some(a) = &mut f.ahead { a.landing.go(&mut work, f64::INFINITY, &mut |_, _, _, _| {}) }
        }
        self.busy = work < WORK_A_TICK / 2;
    }

    /// One touch's sound.
    fn land(&mut self, sim: &Sim, t: Touch, work: &mut i64, ev: &mut Vec<Event>) {
        let w = &sim.world;
        // (A piece may have settled into the grid since: then it is let go.)
        let Some(f) = self.pieces.get_mut(&t.id) else { return };
        let known: Known = match &f.ring {
            Voice::Rings(r) => r.clone(),
            Voice::Mute => return,
            _ => {
                if matches!(f.ring, Voice::Wait) { f.ring = sim.bodies.pieces.get(t.piece).filter(|p| p.id == t.id).map_or(Voice::Mute, |p| start(p, &w.subs)) }
                let Voice::Making(m) = core::mem::replace(&mut f.ring, Voice::Wait) else { f.ring = Voice::Mute; return };
                let (making, m, own) = *m;
                Rc::new((Rc::new(making.hurry(work)), m, own))
            }
        };
        let (ring, own, sub) = (&known.0, &known.1, known.2);
        let mut landing = match f.ahead.take() {
            Some(a) if as_foreseen(&a, &t, ring.reach) => a.landing,
            _ => {
                let Some(l) = Landing::new(ring.clone(), own, &t.on, t.fall, own_seed(sim, t.id), t.seed) else { return };
                l
            }
        };
        f.look = w.tick + 1;
        // The first blow at least.
        while landing.hits.is_empty() && !landing.done() { let mut some = 20_000; landing.go(&mut some, f64::INFINITY, &mut |_, _, _, _| {}); *work -= 20_000 - some }
        let Some(s) = landing.tell(0, 0) else { return };
        let more = !landing.done() && self.tails.len() < RATTLES;
        let last = s.later.last().map_or(0, |h| h.after_us as u64);
        let fastest = s.later.iter().map(|h| h.speed_mm_s).max().unwrap_or(0) as f64 / 1000.0;
        // (Of a rattle still going on it is only known that it dies down.)
        f.told = if more { Told { until: t.tick + 1 + 19, speed: fastest.max(0.5 * t.fall.speed) } } else if s.later.is_empty() { Told::default() } else { Told { until: t.tick + 1 + last / 50_000, speed: fastest } };
        let hit = t.on.is[1];
        ev.push(knock(s, hit, sub, t.at, t.seed));
        if more { self.tails.push(Tail { from: landing.hits.len(), landing, tick: w.tick, hit, sub, at: t.at, seed: t.seed }) }
    }
}

fn knock(s: crate::strike::Strike, hit: u8, sub: u8, at: [i32; 3], seed: u64) -> Event {
    Event { kind: Kind::Impact, material: hit, material2: sub, at, strength: s.energy(), seed, strike: Some(Box::new(s)), how: crate::event::How::Plain, cause: None, sung: None }
}

/// The corners of a piece's cells, m, each once (up to eight cells share one),
/// for its first 4,096 cells.
fn corners(p: &Piece) -> impl Iterator<Item = [f64; 3]> + '_ {
    let cells = || p.cells.iter().take(4_096).map(|(c, _)| *c);
    let (mut lo, mut hi) = ([i32::MAX; 3], [i32::MIN; 3]);
    for c in cells() { for a in 0..3 { lo[a] = lo[a].min(c[a]); hi[a] = hi[a].max(c[a]) } }
    let n: [usize; 3] = core::array::from_fn(|a| (hi[a] as i64 - lo[a] as i64 + 2).max(0) as usize);
    // (A bit for each place. A piece too spread out for that tells some twice.)
    let all = n.iter().try_fold(1usize, |m, &v| m.checked_mul(v)).filter(|&m| m < 1 << 22);
    let mut told = vec![0u64; all.map_or(0, |m| m / 64 + 1)];
    cells().flat_map(|c| (0..8).map(move |k| [c[0] + (k & 1), c[1] + (k >> 1 & 1), c[2] + (k >> 2 & 1)])).filter(move |q| {
        if told.is_empty() { return true }
        let i = ((q[0] - lo[0]) as usize * n[1] + (q[1] - lo[1]) as usize) * n[2] + (q[2] - lo[2]) as usize;
        let new = told[i / 64] >> (i % 64) & 1 == 0;
        told[i / 64] |= 1 << (i % 64);
        new
    }).map(|q| q.map(|v| v as f64 * H))
}

/// What is found of a landing, corner by corner: how fast the fastest came down,
/// what the lowest met, where and how far from its top, when the first got there
/// and how far it had come by then.
struct Down { speed: f64, hit: Option<[usize; 3]>, z_low: f64, place: [f64; 3], when: f64, fallen: f64 }

impl Down {
    fn look(&mut self, sim: &Sim, f: &Flight, now: &Flight, n: [f64; 3]) {
        let local = Vector::new(n[0] as f32, n[1] as f32, n[2] as f32);
        let (a, b) = (v3(f.pose * local), v3(now.pose * local));
        let sink = |fl: &Flight, at: [f64; 3]| -(fl.vel[2] + fl.spin[0] * (at[1] - fl.com[1]) - fl.spin[1] * (at[0] - fl.com[0]));
        // How fast this corner came down (as last seen, and what falling
        // the rest of the way added), and whether it has stopped.
        let v = fell(sink(f, a), a[2] - b[2]);
        if v < SETTLED || sink(now, b) > 0.5 * v { return }
        let Some((top, what)) = ground_under(sim, b) else { return };
        if b[2] - top > NEAR { return }
        if v > self.speed { self.speed = v }
        // (When it got there, and how far it had come down by then.)
        let t = ((a[2] - top) / v.max(0.1)).clamp(0.0, 0.05);
        if t < self.when || self.hit.is_none() { self.when = t; self.fallen = (a[2] - top).max(0.0) }
        if b[2] - top < self.z_low { self.z_low = b[2] - top; self.hit = Some(what); self.place = b }
    }
}

/// Whether a piece struck something in the last tick, and how.
fn touch(sim: &Sim, piece: usize, p: &Piece, f: &Flight, now: &Flight) -> Option<Touch> {
    let w = &sim.world;
    // Nothing on it was moving down fast enough to sound: at rest.
    if (0..3).all(|a| f.vel[a] == 0.0 && f.spin[a] == 0.0 && now.vel[a] == 0.0) { return None }
    // Its corners: the ringing's own if it is known, or its cells'.
    let mut down = Down { speed: 0.0, hit: None, z_low: f64::INFINITY, place: [0.0; 3], when: 0.05, fallen: 0.0 };
    let cells = |down: &mut Down| for n in corners(p) { down.look(sim, f, now, n) };
    match &f.ring {
        Voice::Rings(r) => for n in &r.0.nodes { down.look(sim, f, now, *n) },
        Voice::Making(m) => for n in &m.0.ring.nodes { down.look(sim, f, now, *n) },
        _ => cells(&mut down),
    }
    // A big piece rings on coarser cells than its own, and their corners can
    // miss what it lands on: if something has stopped it, its own cells tell.
    if down.hit.is_none() && p.cells.len() > MAX_CELLS && now.vel[2] - f.vel[2] > -0.025 * G { cells(&mut down) }
    let Down { speed, hit, z_low, place, when, fallen } = down;
    let hit = hit?;
    if w.tick <= f.told.until && speed <= f.told.speed { return None }
    // The vertical and the spin in the piece's own frame as it touched: the
    // engine has since pushed it back out of the ground, and tipped it a little.
    let ax = axes(&f.pose).map(|a| turned(a, f.spin, when));
    let up: [f64; 3] = core::array::from_fn(|a| ax[a][2]);
    let spin: [f64; 3] = core::array::from_fn(|a| dot(ax[a], f.spin));
    let fall = Fall { up, speed: fell(-f.vel[2], fallen), spin, grass: false, rattle: true };
    let at = Bodies::cell_of([place[0] as f32, place[1] as f32, place[2] as f32]).map(|v| v as i32);
    let seed = place_seed(sim, place, place[2] - z_low);
    let mass = sim.bodies.physics.bodies[p.handle].mass() as f64;
    Some(Touch { piece, id: p.id, tick: w.tick, on: ground_at(sim, hit), at, seed, fall, energy: mass * speed * speed })
}
