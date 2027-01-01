//! Sleeping bricks: bricks that nothing can change are not stepped.
//!
//! A brick sleeps only when stepping it would give back exactly the cells it
//! holds, so a world with sleeping bricks has the same bits, tick for tick,
//! as one that steps every brick. The flags are derived state: they are not
//! part of the hash or a checkpoint (a world loaded from one starts with
//! every brick awake), so peers and late joiners agree whatever their flags.
//!
//! # The rule
//!
//! At the end of a tick, brick B sleeps through the next tick when all of
//! these hold:
//!
//! 1. **B is inside the box**: no cell of it on the box's sides or top,
//!    and the cells within [`MARGIN`] of it are inside the box (the floor may
//!    cut them off). Side and top cells take sunlight, skylight and the
//!    surroundings' heat radiation every tick, count their outward faces as
//!    exposed (they radiate, with tick-seeded packets), touch the air
//!    outside and the wind at the box's sides, and book what crosses there.
//! 2. **Everything near B is still**: every cell within [`MARGIN`] cells of
//!    B (a box, B's own cells too) is not permeable (opaque), holds no
//!    nuclear store, is not a seed of the flame's reach
//!    ([`crate::chem::flame_seed`]), and was changed by nothing during the
//!    tick: no phase, command, edit, structure or falling body. Why each:
//!    - *unchanged, out to two cells*: diffusion is the one phase that reads
//!      other cells for an opaque cell. A cell's diffusion reads its six
//!      faces (itself and its neighbours) and the flux limiters of itself
//!      and its neighbours, and a neighbour's limiter reads all of the
//!      neighbour's faces: so it reads every cell within two steps. With
//!      those as they were a tick ago (and the air speeds, rule 3), it gives
//!      what it gave a tick ago, which changed nothing.
//!    - *unchanged in every phase*, not just over the whole tick: so B's
//!      cells were the same between every pair of phases, and each later
//!      phase (carrying, the reaction, radiation) met the same cell last
//!      tick and left it alone.
//!    - *not permeable*: air never carries into or out of such a cell
//!      (`transport::advect` skips it), the flow can't hold a block of them
//!      open, and a non-permeable cell is reached by the flame only if it is
//!      itself a seed (the reach spreads only through permeable cells), so
//!      its reach, and with it its side and its reaction, depend on it
//!      alone. Light stops at its surface, so with opaque cells all around,
//!      B's cells emit nothing (no exposed face) and no packet or sweep
//!      reaches them.
//!    - *not a reach seed*: a seed's eddy scale is its whole flame patch's.
//!    - *no nuclear store*: decay changes the store every tick.
//! 3. **No air moves at B**: every face of every cell within one cell of B
//!    has zero air speed in the flow the next tick's diffusion uses, and did
//!    in the flow this tick's used. Diffusion mixes gas through porous
//!    solids faster in moving air (`transport::diffuse_face`), and gusts of
//!    wind change it from tick to tick.
//! 4. **No nuclear store anywhere in the world**: ionising radiation passes
//!    through solid matter (as packets, up to `rad::MAX_STEPS` cells, or as a
//!    field sweeping the whole box), so a decaying store anywhere can heat a
//!    cell anywhere, with tick-seeded packets.
//! 5. **Nothing global changed**: the surroundings' temperature and air are
//!    as they were, and no hook replaces a phase that writes cells (the GPU's
//!    or a peer's: those step every brick and don't report changes).
//!
//! The steady sources' light (`rad::Steady`), each part traced every few
//! ticks and deposited on the ticks between, needs no rule of its own. B's
//! cells were unchanged last tick (rule 2), and every part's deposits are
//! non-negative, so every part deposited last tick held 0 for B's cells. The
//! one part retraced this tick enters only at the box's sides and top
//! (never B's cells, rule 1) and stops at the first opaque surface, so with
//! opaque cells all around B (rule 2) it holds 0 for them too. (Opacity
//! alone isn't enough: a part traced a few ticks before a nearby cell
//! turned opaque can still hold light for B's cells; rule 2's "unchanged
//! last tick" is what keeps B from sleeping while it does.)
//!
//! Waking:
//! - a command or an edit ([`World::set`], [`World::get_mut`]) to a cell
//!   wakes its brick and the 26 around it before the tick's first phase;
//! - just before radiation, a sleeping brick wakes if a cell beside it has
//!   become permeable during the tick (the reaction burnt it open), since
//!   light could now reach B through it;
//! - at the end of each tick the rule is checked afresh for every brick, so
//!   a change near B (in a phase, by the structure or a falling body) wakes
//!   it for the next tick.
//!
//! Skipping a sleeping brick: [`World::run_phase`] leaves its `next` alone
//! (it holds the brick's cells: copied when the brick fell asleep, and
//! neither buffer is written while it sleeps), radiation does not work out
//! its emission, and [`World::map_cells`] gives `T::default()` for the cells
//! of a sleeping brick with no awake neighbour brick (no stepped brick
//! reads more than two cells into its neighbours).

use crate::cell::Cell;
use crate::units::Temperature;
use crate::world::{World, B, BRICK_CELLS, FACE_STEPS, NO_SLOT};

/// Every cell of a brick (its change bits all set).
pub const ALL: [u64; 8] = [u64::MAX; 8];
/// How far around a sleeping brick, in cells, everything must be still.
pub const MARGIN: usize = 2;

/// Which bricks are stepped, and what each tick changed (derived state).
#[derive(Clone, Debug)]
pub struct Sleep {
    /// Let bricks sleep. Off, every brick is stepped every tick: the reference.
    pub enabled: bool,
    /// Per brick: stepped this tick.
    pub awake: Vec<bool>,
    /// Per brick: awake, or beside an awake brick (its per-cell values are
    /// worked out by [`World::map_cells`]).
    pub active: Vec<bool>,
    pub all_awake: bool,
    pub all_active: bool,
    /// Per brick: its changes are noted cell by cell this tick.
    pub watched: Vec<bool>,
    pub any_watched: bool,
    /// Per brick, the cells changed this tick (bit `l % 64` of word `l / 64`;
    /// all set for an unwatched brick).
    pub changed: Vec<[u64; 8]>,
    touched: Vec<bool>,
    any_touched: bool,
    /// Bricks changed from outside the phases since [`Sleep::take_edited`]
    /// was last called (for a GPU that keeps the state between ticks;
    /// never read by the simulation).
    edited: Vec<bool>,
    /// Per brick: no air moved at it in the flow checked at the end of the last tick.
    still: Vec<bool>,
    /// The surroundings when the rule was last checked.
    seen: Option<(Temperature, Cell)>,
    /// No hook replaces a cell-writing phase this tick.
    allowed: bool,
    /// Nothing is asleep or watched, and every change bit is set.
    idle: bool,
    /// Bricks asleep now.
    pub asleep: usize,
}

impl Sleep {
    pub fn new(bricks: usize) -> Sleep {
        Sleep {
            enabled: true, awake: vec![true; bricks], active: vec![true; bricks], all_awake: true, all_active: true,
            watched: vec![false; bricks], any_watched: false, changed: vec![ALL; bricks], touched: vec![false; bricks], any_touched: false, edited: vec![false; bricks],
            still: vec![false; bricks], seen: None, allowed: true, idle: true, asleep: 0,
        }
    }

    /// Notes that a cell of brick `b` was changed from outside the phases.
    #[inline]
    pub fn touch(&mut self, b: usize) { self.touched[b] = true; self.any_touched = true; self.edited[b] = true }

    /// Wakes brick `b` for this tick without counting a cell of it as
    /// changed from outside (no GPU re-upload: [`Sleep::take_edited`] doesn't
    /// list it). For something that changes no cell but must be seen: a
    /// body's load on it (`World::body_loads`).
    #[inline]
    pub fn wake(&mut self, b: usize) { self.touched[b] = true; self.any_touched = true }

    /// The bricks changed from outside the phases (`World::set`,
    /// `World::get_mut`) since the last call, in brick order; clears them.
    pub fn take_edited(&mut self) -> Vec<usize> {
        let v = (0..self.edited.len()).filter(|&b| self.edited[b]).collect();
        self.edited.fill(false);
        v
    }

    #[inline]
    pub fn is_awake(&self, b: usize) -> bool { self.all_awake || self.awake[b] }
}

/// Sets the change bits of the cells that differ between `old` and `new`.
#[inline]
pub(crate) fn note_changes(old: &[Cell], new: &[Cell], ch: &mut [u64; 8]) {
    for w in 0..8 {
        if ch[w] == u64::MAX { continue }
        let mut bits = 0u64;
        for k in 0..64 { if old[w * 64 + k] != new[w * 64 + k] { bits |= 1 << k } }
        ch[w] |= bits;
    }
}

impl World {
    /// Wakes every brick and stops watching any.
    pub fn wake_all(&mut self) {
        let s = &mut self.sleep;
        if s.idle { return }
        s.awake.fill(true);
        s.active.fill(true);
        s.all_awake = true;
        s.all_active = true;
        s.watched.fill(false);
        s.any_watched = false;
        s.changed.fill(ALL);
        s.still.fill(false);
        s.asleep = 0;
        s.idle = true;
    }

    /// Wakes the bricks holding cells `cells` for radiation this tick, as
    /// [`World::sleep_before_radiation`] wakes one: a sleeping piece's cells
    /// stand in a brick's cells for radiation (`Bodies::occupy`), and a
    /// sleeping brick is not settled.
    pub(crate) fn wake_for_radiation(&mut self, cells: impl Iterator<Item = usize>) {
        if self.sleep.all_awake { return }
        let mut woke = false;
        for i in cells {
            let b = i / BRICK_CELLS;
            if !self.sleep.awake[b] { self.sleep.awake[b] = true; self.sleep.changed[b] = ALL; woke = true }
        }
        if woke { self.refresh_active() }
    }

    fn refresh_active(&mut self) {
        let s = &mut self.sleep;
        s.asleep = s.awake.iter().filter(|&&a| !a).count();
        s.all_awake = s.asleep == 0;
        if s.all_awake { s.active.fill(true); s.all_active = true; return }
        for b in 0..s.awake.len() {
            s.active[b] = s.awake[b] || self.index.neighbours[b].iter().any(|&n| n != NO_SLOT && s.awake[n as usize]);
        }
        s.all_active = s.active.iter().all(|&a| a);
    }

    /// The start of a tick, before its commands: `allowed` is false when a
    /// hook replaces a phase that writes cells.
    pub fn sleep_begin(&mut self, allowed: bool) {
        let seen = (self.ambient, self.outside_air);
        self.sleep.allowed = allowed;
        if !self.sleep.enabled || !allowed || self.sleep.seen != Some(seen) { self.wake_all(); return }
        if self.sleep.idle { return }
        let s = &mut self.sleep;
        for b in 0..s.changed.len() { s.changed[b] = if s.watched[b] { [0; 8] } else { ALL } }
    }

    /// After the tick's commands: whatever was edited wakes, with the bricks
    /// around it, before any phase runs.
    pub fn sleep_after_commands(&mut self) {
        if !self.sleep.any_touched { return }
        let mut woke = false;
        let s = &mut self.sleep;
        for b in 0..s.touched.len() {
            if !s.touched[b] { continue }
            s.touched[b] = false;
            s.changed[b] = ALL;
            for n in core::iter::once(b as u32).chain(self.index.neighbours[b]) {
                if n != NO_SLOT && !s.awake[n as usize] { s.awake[n as usize] = true; woke = true }
            }
        }
        s.any_touched = false;
        if woke { self.refresh_active() }
    }

    /// Just before radiation: a sleeping brick wakes if a cell beside it
    /// became permeable during this tick (light could reach it through it).
    pub fn sleep_before_radiation(&mut self) {
        if self.sleep.all_awake { return }
        let mut woke = false;
        for b in 0..self.bricks() {
            if self.sleep.awake[b] { continue }
            let open = FACE_STEPS.iter().enumerate().any(|(k, &f)| {
                let n = self.index.neighbours[b][f];
                if n == NO_SLOT || !self.sleep.awake[n as usize] { return false }
                // The layer of the neighbour that faces B.
                let (axis, plus) = (k / 2, k % 2 == 1);
                let layer = if plus { 0 } else { B - 1 };
                (0..B * B).any(|j| {
                    let (u, v) = (j % B, j / B);
                    let p = match axis { 0 => [layer, u, v], 1 => [u, layer, v], _ => [u, v, layer] };
                    let l = (p[2] * B + p[1]) * B + p[0];
                    self.cells[n as usize * BRICK_CELLS + l].permeable(&self.subs)
                })
            });
            if open { self.sleep.awake[b] = true; self.sleep.changed[b] = ALL; woke = true }
        }
        if woke { self.refresh_active() }
    }

    /// The end of a tick: checks the rule for every brick (see the module
    /// docs). `still(lo, hi)` says whether no air moves across any face of
    /// the cells in the box `lo..hi`, in the flow the next tick's diffusion
    /// will use.
    pub fn sleep_end(&mut self, still: impl Fn([usize; 3], [usize; 3]) -> bool) {
        let n = self.bricks();
        if self.sleep.any_touched {
            let s = &mut self.sleep;
            for b in 0..n { if s.touched[b] { s.touched[b] = false; s.changed[b] = ALL } }
            s.any_touched = false;
        }
        if !self.sleep.enabled || !self.sleep.allowed { self.wake_all(); return }
        let seen = (self.ambient, self.outside_air);
        let (bx, by, bz) = (self.bx as i32, self.by as i32, self.bz as i32);
        let subs = &self.subs;
        // Bricks that could sleep: inside the box, and solid through.
        let solid = |b: usize| self.cells[b * BRICK_CELLS..(b + 1) * BRICK_CELLS].iter().all(|c| !c.permeable(subs));
        let candidate: Vec<bool> = (0..n).map(|b| {
            let k = self.index.keys[b];
            k[0] >= 1 && k[0] < bx - 1 && k[1] >= 1 && k[1] < by - 1 && k[2] < bz - 1 && (!self.sleep.awake[b] || solid(b))
        }).collect();
        if !candidate.iter().any(|&c| c) {
            self.wake_all();
            self.sleep.seen = Some(seen);
            return;
        }
        // Each still cell (rule 2) of the bricks watched this tick.
        let quiet: Vec<[u64; 8]> = (0..n).map(|b| {
            let mut q = [0u64; 8];
            if !self.sleep.watched[b] { return q }
            let ch = &self.sleep.changed[b];
            for l in 0..BRICK_CELLS {
                if ch[l >> 6] >> (l & 63) & 1 == 1 { continue }
                let c = &self.cells[b * BRICK_CELLS + l];
                if c.nuclear.0 == 0 && !c.permeable(subs) && !crate::chem::flame_seed(c, subs) { q[l >> 6] |= 1 << (l & 63) }
            }
            q
        }).collect();
        let quiet_at = |x: usize, y: usize, z: usize| { let i = self.idx(x, y, z); quiet[i / BRICK_CELLS][(i % BRICK_CELLS) >> 6] >> (i & 63) & 1 == 1 };
        // Rule 4, worked out only when some brick could sleep.
        let mut nuclear: Option<bool> = None;
        let mut asleep = vec![false; n];
        let mut still_now = vec![false; n];
        for b in 0..n {
            if !candidate[b] || quiet[b] != ALL { continue }
            let (ox, oy, oz) = self.brick_origin(b);
            let (lo, hi) = ([ox - MARGIN, oy - MARGIN, oz.saturating_sub(MARGIN)], [ox + B + MARGIN, oy + B + MARGIN, oz + B + MARGIN]);
            let box_quiet = (lo[2]..hi[2]).all(|z| (lo[1]..hi[1]).all(|y| (lo[0]..hi[0]).all(|x| quiet_at(x, y, z))));
            if !box_quiet { continue }
            still_now[b] = still([ox - 1, oy - 1, oz.saturating_sub(1)], [ox + B + 1, oy + B + 1, oz + B + 1]);
            if !(still_now[b] && self.sleep.still[b]) { continue }
            let any_nuclear = *nuclear.get_or_insert_with(|| self.cells.iter().any(|c| c.nuclear.0 > 0));
            asleep[b] = !any_nuclear;
        }
        // Watch the candidates and the bricks around them next tick.
        let watched: Vec<bool> = (0..n).map(|b| candidate[b] || self.index.neighbours[b].iter().any(|&m| m != NO_SLOT && candidate[m as usize])).collect();
        for b in 0..n {
            if asleep[b] && self.sleep.awake[b] {
                // Falling asleep: `next` holds the brick's cells from now on.
                let r = b * BRICK_CELLS..(b + 1) * BRICK_CELLS;
                let (cells, next) = (&self.cells, &mut self.next);
                next[r.clone()].copy_from_slice(&cells[r]);
            }
        }
        let s = &mut self.sleep;
        for b in 0..n { s.awake[b] = !asleep[b] }
        s.still = still_now;
        s.any_watched = watched.iter().any(|&w| w);
        s.watched = watched;
        s.seen = Some(seen);
        s.idle = false;
        self.refresh_active();
    }
}
