//! The flow of a valley's windows ([`Flow::step_windows`]) on the GPU, by
//! the whole box's kernels (`flow.wgsl`). A window is a box of bricks, not
//! all of them in the pool: the rest is coarse air, whose blocks are worked
//! out here and sent when they change (once a coarse step). So are the other
//! things that change seldom: which cells of each block are open, how
//! exposed it is to the wind, the pressure solve's coarse correction, and
//! the coarse flow beyond the window's sides. The windows' velocities and
//! pressure stay on the GPU between ticks, in a buffer of their own, and
//! come back each tick (20 bytes a block), so [`Flow`] stays the copy the
//! rest of the tick reads.

use crate::pool::{changed_runs, Buf, Item, Job, PoolDiffusion, AGG_SCRATCH};
use crate::push64;
use fv_core::cell::Cell;
use fv_core::flow::{Flow, Measure, EXPOSE_REACH, FR, FRESH_CYCLES};
use fv_core::levels::{Fields, Levels, CC};
use fv_core::substance::{CELL_VOLUME_ML, GASES, GAS_SPECIFIC_HEAT};
use fv_core::world::{BrickRef, Kept, World, B, BRICK_CELLS};
use std::collections::HashMap;

/// Blocks along a brick's edge, and in a brick.
const BB: usize = B / FR;
pub(crate) const BRICK_BLOCKS: usize = BB * BB * BB;
/// Words a block takes of the windows' block arrays: `flow.wgsl`'s, then the
/// coarse correction's scratch.
const FLOW_WORDS: usize = AGG_SCRATCH + 18;
/// Of those, where the velocities a tick leaves start, and the pressure.
const VEL: usize = 3;
const PRESSURE: usize = 21;
/// Words of `win` before the first window's (`flow.wgsl`'s W_ and H_).
const SHARED: usize = 16;
const HEAD: usize = 20;
/// Words of a block that isn't in the pool.
const AWAY: usize = 7;
const IS_AWAY: u32 = 1 << 31;

/// Where a flow lies: its first cell in the box, its blocks, and which of
/// its sides are the box's.
#[derive(Clone, PartialEq)]
struct Place { origin: [usize; 3], n: [usize; 3], domain: [bool; 6] }

impl Place {
    fn of(f: &Flow) -> Place {
        let (origin, domain) = f.edge.as_ref().map_or(([0; 3], [true; 6]), |e| (e.origin.map(|v| v as usize), e.domain));
        Place { origin, n: [f.cx, f.cy, f.cz], domain }
    }
    fn blocks(&self) -> usize { self.n.iter().product() }
    /// Its bricks along each axis.
    fn bricks(&self) -> [usize; 3] { self.n.map(|n| n / BB) }
    /// Its brick `j`, x fastest, in the box.
    fn brick(&self, j: usize) -> [i32; 3] {
        let n = self.bricks();
        let l = [j % n[0], j / n[0] % n[1], j / (n[0] * n[1])];
        core::array::from_fn(|a| (self.origin[a] / B + l[a]) as i32)
    }
    /// The blocks on each side's face.
    fn side(&self, side: usize) -> usize { self.blocks() / self.n[side / 2] }
}

/// One window's flow as the GPU holds it.
struct One {
    /// Which of the flows it is (0: the first, which holds the others).
    which: usize,
    place: Place,
    /// Its block arrays, from this word of `flow` on.
    base: usize,
    /// Its head in `win`, and its other parts there: beyond its sides, its
    /// bricks, its blocks' words, the leaves above, the blocks not in the
    /// pool, the coarse correction (and the room for it).
    head: usize,
    beyond: [usize; 6],
    bricks: usize,
    blocks: usize,
    above: usize,
    away: usize,
    agg: usize,
    agg_room: usize,
    /// Its blocks' open cells, as the exposure and the coarse correction were
    /// last worked out for.
    masks: Vec<u64>,
    /// Its velocities and pressure as the GPU has them (none if it hasn't).
    held: Vec<u32>,
}

/// A brick that isn't in the pool: what its cells were made of, its blocks'
/// open cells, and what the flow needs of them.
struct Coarse { kept: Option<Kept>, from: [Option<(Fields, i64)>; CC], masks: [u8; BRICK_BLOCKS], words: Vec<u32> }

/// The windows' buffers, and what is in them.
pub(crate) struct Windows {
    win: wgpu::Buffer,
    pub flow: wgpu::Buffer,
    pub read: wgpu::Buffer,
    /// `win` as it was last written.
    was: Vec<u32>,
    /// The pool's kernels' bindings with these buffers in the sides' and the
    /// face scratch's places. (None since either's buffers were made again.)
    pub group: Option<wgpu::BindGroup>,
    ones: Vec<One>,
    /// Bricks not in the pool, and the air they were worked out against.
    coarse: HashMap<[i32; 3], Coarse>,
    air: Vec<u32>,
    /// The tick the flows were last worked out here for.
    tick: Option<u64>,
    /// The pool's face velocities are these flows' as they stand: nothing
    /// they follow from has changed since they were made.
    pub made: bool,
    /// Most words of `win` and of `flow` this device can hold.
    most: [usize; 2],
}

/// The velocities and the pressure of a flow, as words.
fn words_of(f: &Flow) -> Vec<u32> {
    let nb = f.vel.len();
    let mut v = Vec::with_capacity(5 * nb);
    for a in &f.vel { v.extend(a.map(|x| x as u32)) }
    if f.pressure.len() == nb { for &p in &f.pressure { push64(&mut v, p) } } else { v.resize(5 * nb, 0) }
    v
}

/// Flow `j` of the windows' (0: the first, which holds the others in its edge).
fn nth(flow: &Flow, j: usize) -> &Flow { if j == 0 { flow } else { &flow.edge.as_ref().expect("a window's flow").others[j - 1] } }
fn nth_mut(flow: &mut Flow, j: usize) -> &mut Flow { if j == 0 { flow } else { &mut flow.edge.as_mut().expect("a window's flow").others[j - 1] } }
fn flows(flow: &Flow) -> usize { 1 + flow.edge.as_ref().map_or(0, |e| e.others.len()) }

/// The wind this tick, as [`Flow::tick_wind`] would leave it: `wind`, `wind_now`.
pub(crate) fn wind_of(w: &World, flow: &Flow) -> ([i64; 2], Option<[i64; 2]>) {
    let mut f = Flow { cx: 0, cy: 0, cz: 0, vel: Vec::new(), wind: flow.wind, wind_mean: flow.wind_mean, wind_now: flow.wind_now, pressure: Vec::new(), edge: None, exposure: Default::default(), agg: Default::default() };
    f.tick_wind(w);
    (f.wind, f.wind_now)
}

/// Each block of a brick's open cells (a bit each, x + 2y + 4z).
pub(crate) fn open_cells(cells: &[Cell], subs: &[fv_core::substance::Substance]) -> [u8; BRICK_BLOCKS] {
    let mut m = [0u8; BRICK_BLOCKS];
    for (l, c) in cells.iter().enumerate() {
        if !fv_core::transport::carries(c, subs) { continue }
        let (x, y, z) = World::local_xyz(l);
        m[(z / FR * BB + y / FR) * BB + x / FR] |= 1 << (x % FR + y % FR * 2 + z % FR * 4);
    }
    m
}

/// What `win` starts with: the air every window's cells are measured against.
fn shared_words(w: &World, measure: &Measure) -> Vec<u32> {
    let mut v = vec![0u32; SHARED];
    let mk = |t: i64| u32::try_from(t).ok().filter(|&t| t < 1 << 30).expect("the background's air below 10⁶ K");
    let (_, mass) = w.reference(0);
    (v[2], v[3]) = (mass as u32, (mass as u64 >> 32) as u32);
    v[5] = v.len() as u32;
    for z in 0..w.nz {
        let (t, more) = measure.air().get(z).copied().unwrap_or((0, 0));
        v.extend([mk(w.reference(z).0.0), mk(t)]);
        push64(&mut v, more);
    }
    v[6] = v.len() as u32;
    if let Some(g) = w.gen.as_ref() {
        v[1] = 1;
        v[4] = mk(g.gen.params().climate.ground.0);
        for ml in 0..=CELL_VOLUME_ML {
            let gas = g.gen.air_gas(ml);
            push64(&mut v, gas.iter().map(|m| m.0).sum());
            push64(&mut v, (0..GASES).map(|k| (gas[k] * GAS_SPECIFIC_HEAT[k]).0).sum());
        }
    }
    v
}

impl Windows {
    /// Buffers of so many words, or none if the device hasn't the memory.
    async fn buffers(device: &wgpu::Device, win: usize, flow: usize) -> Option<[wgpu::Buffer; 3]> {
        use wgpu::BufferUsages as U;
        let scopes = [wgpu::ErrorFilter::Validation, wgpu::ErrorFilter::OutOfMemory].map(|f| device.push_error_scope(f));
        let make = |label, words: usize, usage| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: words as u64 * 4, usage, mapped_at_creation: false });
        let all = [make("windows", win, U::STORAGE | U::COPY_DST), make("windows' flow", flow, U::STORAGE | U::COPY_DST | U::COPY_SRC), make("windows' flow read", flow / FLOW_WORDS * 5, U::MAP_READ | U::COPY_DST)];
        let mut failed = false;
        for s in scopes.into_iter().rev() { failed |= s.pop().await.is_some() }
        (!failed).then_some(all)
    }

    pub fn win(&self) -> &wgpu::Buffer { &self.win }

    async fn new(device: &wgpu::Device) -> Option<Windows> {
        let [win, flow, read] = Self::buffers(device, 64, FLOW_WORDS).await?;
        let l = device.limits();
        let most = (l.max_buffer_size.min(l.max_storage_buffer_binding_size as u64) / 4) as usize;
        Some(Windows { win, flow, read, was: vec![0; 64], group: None, ones: Vec::new(), coarse: HashMap::new(), air: Vec::new(), tick: None, made: false, most: [most; 2] })
    }

    /// Where the flow is read back, and how many words.
    pub fn back(&self) -> (&wgpu::Buffer, usize) { (&self.read, self.ones.iter().map(|o| 5 * o.place.blocks()).sum()) }

    /// Writes `words` of `win` from word `at` on, what differs from what is
    /// there; the bytes sent.
    fn put(&mut self, queue: &wgpu::Queue, at: usize, words: &[u32]) -> u64 {
        let mut up = 0;
        let old = &mut self.was[at..at + words.len()];
        changed_runs(old, words, |q| {
            queue.write_buffer(&self.win, ((at + q.start) * 4) as u64, bytemuck::cast_slice(&words[q.clone()]));
            up += q.len() as u64 * 4;
        });
        old.copy_from_slice(words);
        up
    }

    /// Lays the windows out in the buffers, each coarse correction with room
    /// to grow; larger buffers if they don't fit. Whether there is room for them.
    async fn lay(&mut self, device: &wgpu::Device, places: Vec<(usize, Place)>, masks: Vec<Vec<u64>>, agg: &[usize]) -> bool {
        let mut at = self.air.len();
        let mut base = 0;
        self.ones.clear();
        for (((which, place), masks), &agg) in places.into_iter().zip(masks).zip(agg) {
            let nb = place.blocks();
            let mut take = |n: usize| { let o = at; at += n; o };
            let head = take(HEAD);
            let beyond = core::array::from_fn(|side| if place.domain[side] { 0 } else { take(place.side(side)) });
            let (bricks, blocks, above, away) = (take(nb / BRICK_BLOCKS), take(nb), take(place.n[0] * place.n[1]), take(nb * AWAY));
            let agg_room = agg + agg / 4;
            let agg = take(agg_room);
            self.ones.push(One { which, place, base, head, beyond, bricks, blocks, above, away, agg, agg_room, masks, held: Vec::new() });
            base += nb * FLOW_WORDS;
        }
        let need = [at, base];
        if need[0] > self.most[0] || need[1] > self.most[1] { self.ones.clear(); return false }
        let have = [&self.win, &self.flow].map(|b| b.size() as usize / 4);
        if need[0] > have[0] || need[1] > have[1] {
            // (With room to spare, so a growing fire doesn't make them each tick.)
            let make: [usize; 2] = core::array::from_fn(|k| if need[k] > have[k] { (need[k] + need[k] / 4).min(self.most[k]) } else { have[k] });
            let Some([win, flow, read]) = Self::buffers(device, make[0], make[1].div_ceil(FLOW_WORDS) * FLOW_WORDS).await else {
                // (Not asked for again.)
                self.most = have;
                self.ones.clear();
                return false;
            };
            self.was = vec![0; make[0]];
            (self.win, self.flow, self.read, self.group) = (win, flow, read, None);
        }
        true
    }

    /// The bricks of the windows that aren't in the pool, each worked out
    /// again only if what it is made of has changed.
    fn coarse_bricks(&mut self, lv: &Levels, w: &World, measure: &Measure, keys: impl Iterator<Item = [i32; 3]>) {
        let mut was = std::mem::take(&mut self.coarse);
        let mut cells = vec![Cell::default(); BRICK_CELLS];
        for k in keys {
            let from = lv.ghost_fields(k);
            let kept = match w.brick_ref(k[0] as usize, k[1] as usize, k[2] as usize) { BrickRef::Kept(k) => Some(k), _ => None };
            if let Some(c) = was.remove(&k) { if c.from == from && c.kept.as_ref() == kept { self.coarse.insert(k, c); continue } }
            lv.window_brick_away(w, k, &from, &mut cells);
            let mut masks = [0u8; BRICK_BLOCKS];
            let mut words = Vec::with_capacity(BRICK_BLOCKS * AWAY);
            for i in 0..BRICK_BLOCKS {
                let at: [usize; 3] = core::array::from_fn(|a| k[a] as usize * BB + [i % BB, i / BB % BB, i / (BB * BB)][a]);
                let g = measure.block(at, &|x, y, z| cells[(z % B * B + y % B) * B + x % B]);
                masks[i] = g.mask as u8;
                for v in [g.temp, g.over, g.drag] { push64(&mut words, v) }
                words.push(g.leaf[0] as u32 | (g.leaf[1] as u32) << 16);
            }
            let kept = kept.cloned();
            self.coarse.insert(k, Coarse { kept, from, masks, words });
        }
    }
}

impl PoolDiffusion {
    /// Whether the pool's face velocities are the ones `vel` gives this tick
    /// (the flow's, made here with it).
    pub(crate) fn made_now(&self, w: &World, vel: &dyn fv_core::transport::FaceVelocity) -> bool {
        vel.as_flow().is_some() && self.windows.as_ref().is_some_and(|win| win.made && win.tick == Some(w.tick))
    }

    /// Brings what the GPU has of the windows up to `flow`'s and the
    /// world's. The cells' own matter is the pool's (`send_changed` has run
    /// for this tick), and the exposure and the coarse correction are kept in
    /// `flow`, as its own step keeps them. Whether there is room for them.
    pub(crate) async fn send_windows(&mut self, lv: &Levels, w: &World, flow: &mut Flow) -> bool {
        // (The box's blocks are numbered in 32 bits, and the kernels are for 20 cm ones.)
        if FR != 2 || u32::try_from(w.nx as u64 / 2 * (w.ny as u64 / 2) * (w.nz as u64 / 2)).is_err() { return false }
        if (0..flows(flow)).map(|j| nth(flow, j).vel.len()).sum::<usize>() > self.most_blocks { return false }
        let mut win = match self.windows.take() { Some(w) => w, None => match Windows::new(&self.device).await { Some(w) => w, None => return false } };
        let measure = Measure::new(w, [0; 3], w.nz / FR);
        let shared = shared_words(w, &measure);
        // (The coarse bricks' blocks are measured against the same.)
        if shared != win.air || self.windows_for != (w.subs.len(), w.ambient, w.outside_air) {
            win.coarse.clear();
            self.windows_for = (w.subs.len(), w.ambient, w.outside_air);
        }
        let places: Vec<(usize, Place)> = (0..flows(flow)).filter(|&j| !nth(flow, j).vel.is_empty()).map(|j| (j, Place::of(nth(flow, j)))).collect();
        let mut lay = shared.len() != win.air.len() || win.ones.len() != places.len() || win.ones.iter().zip(&places).any(|(o, p)| (o.which, &o.place) != (p.0, &p.1));
        win.air = shared;
        let on = win.tick.is_some_and(|t| t + 1 == w.tick);
        win.made &= on;
        let beyond = lay || lv.sub == 0 || !on;
        let away = |k: &[i32; 3]| w.index.slot(*k).is_none();
        win.coarse_bricks(lv, w, &measure, places.iter().flat_map(|(_, p)| (0..p.blocks() / BRICK_BLOCKS).map(|j| p.brick(j))).filter(away));
        self.see_open_cells(w);
        // Each window's blocks' open cells, and what follows from them.
        let mut all_masks = Vec::new();
        let mut agg_words = Vec::new();
        let mut changed = Vec::new();
        for (j, (which, p)) in places.iter().enumerate() {
            let mut masks = vec![0u64; p.blocks()];
            let n = p.bricks();
            for b in 0..p.blocks() / BRICK_BLOCKS {
                let k = p.brick(b);
                let m = match w.index.slot(k) { Some(s) => &self.seen.masks[self.slot_of[s]], None => &win.coarse[&k].masks };
                let o = [b % n[0], b / n[0] % n[1], b / (n[0] * n[1])].map(|v| v * BB);
                for z in 0..BB { for y in 0..BB { for x in 0..BB { masks[((o[2] + z) * p.n[1] + o[1] + y) * p.n[0] + o[0] + x] = m[(z * BB + y) * BB + x] as u64 } } }
            }
            let f = nth_mut(flow, *which);
            let same = !lay && win.ones[j].masks == masks && f.agg.len() > 0 && f.exposure.dist.len() == masks.len();
            if !same || beyond { f.derive_from(&masks) }
            let words = if same { Vec::new() } else { f.agg.to_words(if lay { 0 } else { (win.ones[j].base + AGG_SCRATCH * p.blocks()) as u32 }) };
            assert!(f.agg.scratch_words() <= p.blocks() * (FLOW_WORDS - AGG_SCRATCH), "the coarse correction's scratch fits");
            lay |= !lay && words.len() > win.ones[j].agg_room;
            changed.push(!same);
            agg_words.push(words);
            all_masks.push(masks);
        }
        if lay {
            changed.fill(true);
            // (Laid out for its length, then written for where it came to lie.)
            let agg: Vec<usize> = places.iter().map(|(j, _)| nth(flow, *j).agg.to_words(0).len()).collect();
            if !win.lay(&self.device, places, all_masks, &agg).await { self.windows = Some(win); return false }
            for (o, words) in win.ones.iter().zip(&mut agg_words) { *words = nth(flow, o.which).agg.to_words((o.base + AGG_SCRATCH * o.place.blocks()) as u32) }
        } else {
            for (o, m) in win.ones.iter_mut().zip(all_masks) { o.masks = m }
        }
        let shared = std::mem::take(&mut win.air);
        let mut up = win.put(&self.queue, 0, &shared);
        win.air = shared;
        for j in 0..win.ones.len() {
            let mut parts: Vec<(usize, Vec<u32>)> = Vec::new();
            {
                let o = &win.ones[j];
                let (p, f) = (&o.place, nth(flow, o.which));
                let n = p.n;
                let mut head = vec![0u32; HEAD];
                head[0] = (0..6).filter(|&s| !p.domain[s]).fold(0, |m, s| m | 1 << s);
                for s in 0..6 { head[1 + s] = o.beyond[s] as u32 }
                let nw = if f.edge.is_some() { [w.nx / FR, w.ny / FR] } else { [n[0], n[1]] };
                let first = (p.origin[2] / FR * nw[1] + p.origin[1] / FR) * nw[0] + p.origin[0] / FR;
                for (k, v) in [o.bricks, p.bricks()[0], p.bricks()[1], p.origin[2], first, nw[0], nw[0] * nw[1], o.blocks, o.above, o.away].into_iter().enumerate() { head[7 + k] = v as u32 }
                parts.push((o.head, head));
                // (Looked at every tick: a window made anew part-way through a
                // coarse step takes the coarse flow as it then is.)
                for s in (0..6).filter(|&s| !p.domain[s]) {
                    let (a, u, v) = (s / 2, (s / 2 + 1) % 3, (s / 2 + 2) % 3);
                    let mut words = Vec::with_capacity(p.side(s));
                    for y in 0..n[v] { for x in 0..n[u] {
                        let mut q = [0i64; 3];
                        (q[a], q[u], q[v]) = (if s % 2 == 0 { -1 } else { n[a] as i64 - 1 }, x as i64, y as i64);
                        words.push(i32::try_from(f.block_face(q[0], q[1], q[2], a)).expect("face velocity fits in i32") as u32);
                    }}
                    parts.push((o.beyond[s], words));
                }
                // (From 163 840 on nothing of the wind gets through: `flow::leaf_fade`.)
                let over = f.edge.as_ref().filter(|_| !p.domain[5]);
                let above = (0..n[0] * n[1]).map(|c| over.map_or(0, |e| e.coarse.leaves_above([p.origin[0] + c % n[0] * FR, p.origin[1] + c / n[0] * FR, p.origin[2] + n[2] * FR]).min(1 << 20) as u32)).collect();
                parts.push((o.above, above));
                let (mut bricks, mut coarse, mut held) = (Vec::new(), Vec::new(), Vec::new());
                for b in 0..p.blocks() / BRICK_BLOCKS {
                    let k = p.brick(b);
                    held.push(lv.is_coarse_key(k));
                    match w.index.slot(k) {
                        Some(s) => bricks.push(self.slot_of[s] as u32),
                        None => { bricks.push((coarse.len() / (BRICK_BLOCKS * AWAY)) as u32 | IS_AWAY); coarse.extend_from_slice(&win.coarse[&k].words) }
                    }
                }
                let nb = p.bricks();
                let blocks = (0..p.blocks()).map(|i| {
                    let [x, y, z] = [i % n[0], i / n[0] % n[1], i / (n[0] * n[1])].map(|v| v / BB);
                    debug_assert!(f.exposure.dist[i] as usize <= EXPOSE_REACH);
                    o.masks[i] as u32 | (f.exposure.dist[i] as u32) << 8 | (held[(z * nb[1] + y) * nb[0] + x] as u32) << 16
                }).collect();
                parts.extend([(o.bricks, bricks), (o.blocks, blocks), (o.away, coarse)]);
                if changed[j] { parts.push((o.agg, std::mem::take(&mut agg_words[j]))) }
            }
            for (at, words) in parts { up += win.put(&self.queue, at, &words) }
            // The velocities and the pressure, where they aren't what the last tick left there.
            let o = &mut win.ones[j];
            let now = words_of(nth(flow, o.which));
            let nb = o.place.blocks();
            for (r, at) in [(0..3 * nb, o.base + VEL * nb), (3 * nb..5 * nb, o.base + PRESSURE * nb)] {
                let mut send = |q: std::ops::Range<usize>| {
                    self.queue.write_buffer(&win.flow, ((at + q.start) * 4) as u64, bytemuck::cast_slice(&now[r.clone()][q.clone()]));
                    up += q.len() as u64 * 4;
                };
                if o.held.is_empty() { send(0..r.len()) } else { changed_runs(&o.held[r.clone()], &now[r.clone()], &mut send) }
            }
            o.held = now;
        }
        self.traffic.up += up;
        win.made &= up == 0;
        self.windows = Some(win);
        true
    }

    /// A kernel of flow `f`'s, which lies at `o`, in the wind `wind`; `n` threads.
    fn window_job(&self, w: &World, o: &One, f: &Flow, wind: [i64; 2], cur: u32, (k, p_in, l): (usize, u32, u32), n: usize) -> Item {
        let mut fp = Self::flow_params(w, f, p_in);
        (fp[4], fp[5], fp[7], fp[12], fp[14], fp[15]) = (wind[0] as i32 as u32, wind[1] as i32 as u32, o.base as u32, o.head as u32, l, o.agg as u32);
        let groups = n.div_ceil(64) as u32;
        Item::Run(Job { k, p: self.params(w, cur, 1, false), rp: self.rp, fp, groups: (groups.min(65_535), groups.div_ceil(65_535)), windows: true })
    }

    /// The pool's face velocities from the windows' flow as it stands
    /// (`Flow::face_in`): its inner faces balanced, then every face.
    fn window_faces(&self, w: &World, o: &One, f: &Flow, wind: [i64; 2]) -> [Item; 2] {
        let nb = o.place.blocks();
        [self.window_job(w, o, f, wind, 0, (31, 0, 0), nb), self.window_job(w, o, f, wind, 0, (26, 0, 0), nb * FR * FR * FR)]
    }

    /// The face velocities a tick starts with, for diffusion: the last
    /// tick's flow against the cells and the coarse flow as they are now.
    /// (None, if nothing of that has changed since carrying's were made.)
    pub(crate) fn first_faces(&mut self, w: &World, flow: &Flow) -> Vec<Item> {
        let win = self.windows.as_ref().expect("sent");
        if win.made { return Vec::new() }
        let mut items = Vec::new();
        for o in &win.ones {
            let f = nth(flow, o.which);
            items.push(self.window_job(w, o, f, flow.wind, 0, (29, 0, 0), o.place.blocks()));
            items.extend(self.window_faces(w, o, f, flow.wind));
        }
        self.seen.vel_known.fill(false);
        items
    }

    /// The windows' flow for this tick, submitted (`send_windows` has run):
    /// from the state in copy `cur`, which diffusion left, in the wind
    /// `wind`; then the face velocities carrying reads. The velocities and
    /// the pressure go to the read-back (`Windows::back`, `take_flow`).
    pub(crate) fn window_flow(&mut self, lv: &Levels, w: &World, flow: &Flow, wind: [i64; 2], cur: u32) {
        let ones = std::mem::take(&mut self.windows.as_mut().expect("sent").ones);
        let mut at = 0;
        for o in &ones {
            let f = nth(flow, o.which);
            let nb = o.place.blocks();
            // (A new flow's first solve goes further: `Flow::step_held`. With
            // nothing off balance the extra cycles change nothing.)
            let fresh = f.pressure.iter().all(|&v| v == 0) && (0..nb / BRICK_BLOCKS).any(|b| lv.is_coarse_key(o.place.brick(b)));
            let mut items: Vec<Item> = Self::flow_jobs(true, if fresh { FRESH_CYCLES } else { 0 }).into_iter().map(|j| self.window_job(w, o, f, wind, cur, j, nb)).collect();
            items.extend(self.window_faces(w, o, f, wind));
            items.push(Item::Copy(Buf::Flow, o.base + VEL * nb, Buf::FlowRead, at, 3 * nb));
            items.push(Item::Copy(Buf::Flow, o.base + PRESSURE * nb, Buf::FlowRead, at + 3 * nb, 2 * nb));
            at += 5 * nb;
            self.run_items(&items);
        }
        self.windows.as_mut().expect("sent").ones = ones;
        self.seen.vel_known.fill(false);
    }

    /// The windows' flow as it was read back, into `flow`, which is then as
    /// [`Flow::step_windows`] would have left it.
    pub(crate) fn take_flow(&mut self, w: &World, flow: &mut Flow, (wind, now): ([i64; 2], Option<[i64; 2]>), data: &[u32]) {
        let win = self.windows.as_mut().expect("sent");
        let mean = flow.wind_mean;
        for j in 0..flows(flow) { let f = nth_mut(flow, j); (f.wind, f.wind_now, f.wind_mean) = (wind, now, mean) }
        let mut at = 0;
        for o in win.ones.iter_mut() {
            let n = 5 * o.place.blocks();
            o.held.copy_from_slice(&data[at..at + n]);
            Self::unpack_flow(&o.held, nth_mut(flow, o.which));
            at += n;
        }
        (win.tick, win.made) = (Some(w.tick), true);
    }

    /// The flow the GPU worked out isn't to stand: what it holds of it is sent again.
    pub(crate) fn drop_flow(&mut self) { if let Some(win) = self.windows.as_mut() { win.made = false; for o in win.ones.iter_mut() { o.held.clear() } } }
}
