//! Level-pool lakes: still water below a hollow's spill height as connected
//! bodies, each with one surface level (Fill–Spill–Merge, Barnes et al. 2021;
//! brief 14 D2 option D).
//!
//! **The depression tree.** Built once from the ground lattice by sweeping
//! the samples upward in height (a merge tree; the same order as a
//! Priority-Flood, Barnes et al. 2014). Every closed hollow is a leaf. Where
//! two hollows meet at a saddle they become children of a new node born at
//! that height; where a hollow meets the map's edge (the outlet) it is a
//! root, spilling at that height. Every node knows its own samples (those
//! that joined it at or above its birth), so its fill curve is exact:
//! `S(η) = Σ max(0, η − ground)` over its region, in µm·samples.
//!
//! **The state.** Some nodes are *active*: each holds a volume (µg) at one
//! level, `η` the highest with `area·S(η) ≤ volume`. Every leaf has exactly
//! one active ancestor-or-self, and everything below an active node is full.
//! - Water added to a body raises its level. When it reaches the spill, the
//!   overflow runs over the saddle into the sibling basin (to the deepest
//!   hollow there). When every child of a node is full, they merge: the node
//!   becomes one body with their volumes.
//! - Water taken from a body lowers its level. When it falls below the
//!   saddle its children were joined at, it splits back into them, each at
//!   that level. So only connected water shares a level.
//! - A full root passes what arrives on to the surface water, which carries
//!   it over the outlet sill.
//!
//! **Coupling to a column grid.** Each body's water is shared out over the
//! columns its region touches, exactly what its samples there hold below
//! `η` (the integer remainder spread by wet samples, so the shares sum to the
//! volume). That share is the column's dead storage: the surface solver
//! counts it in the column's level but may not send it anywhere. After each
//! surface step, in a fixed column order:
//! 1. a column that has lost dead water (evaporation, soaking) takes it from
//!    the bodies over it, highest level first;
//! 2. a column's live water fills the bodies over it that have room, lowest
//!    level first (the hollow is the lowest ground in the column);
//! 3. each changed body's shares are recomputed, which moves its water
//!    between its columns: the lake levels out.
//!
//! Books: every change is an integer moved between a column's live water and
//! a body's volume, or between a body's columns with the same sum. Nothing is
//! negative. The order is fixed: bodies' shares are computed in parallel but
//! applied serially in a fixed order, so the result is deterministic.

use std::sync::Arc;

pub const NONE: u32 = u32::MAX;

#[derive(Clone, Debug)]
pub struct Node {
    pub parent: u32,
    pub children: Vec<u32>,
    /// The level it was born at: its lowest ground (a leaf), or the saddle
    /// where its children met.
    pub birth: i64,
    /// The level it spills at: its saddle with a sibling, or (a root) its
    /// outlet to the map's edge.
    pub spill: i64,
    /// Lowest ground in its region.
    pub low: i64,
    /// Ground heights of its own samples, ascending (aligned with `own`), and their prefix sums.
    pub oz: Vec<i64>,
    pub op: Vec<i64>,
    /// Its own samples (lattice indices).
    pub own: Vec<u32>,
    /// Σ(birth − ground) and the count over its children's regions.
    pub ch_full: i64,
    pub ch_cnt: i64,
    /// The deepest leaf below it (where a sibling's overflow runs to).
    pub low_leaf: u32,
    pub root: u32,
}

impl Node {
    /// S(η) for η ≥ birth: Σ max(0, η − ground) over its region, µm·samples.
    #[inline]
    pub fn s_above(&self, eta: i64) -> i64 {
        let k = self.oz.partition_point(|&z| z < eta);
        self.ch_full + self.ch_cnt * (eta - self.birth) + k as i64 * eta - self.op[k]
    }
    /// Samples of its region at or below η (η ≥ birth).
    #[inline]
    pub fn wet_above(&self, eta: i64) -> i64 { self.ch_cnt + self.oz.partition_point(|&z| z <= eta) as i64 }
    pub fn full(&self) -> i64 { self.s_above(self.spill) }
    pub fn count(&self) -> i64 { self.ch_cnt + self.oz.len() as i64 }
}

/// The depression tree of a square lattice of ground heights (µm).
pub struct Tree {
    pub n: usize,
    pub nodes: Vec<Node>,
}

fn find(uf: &mut [u32], mut x: usize) -> usize {
    while uf[x] as usize != x { let p = uf[x] as usize; uf[x] = uf[p]; x = p }
    x
}

impl Tree {
    /// Every sample on the lattice's edge is an outlet, as in
    /// `terrain::fill_to_spill`.
    pub fn build(ground: &[i64], n: usize) -> Tree {
        let nn = n * n;
        assert_eq!(ground.len(), nn);
        let mut order: Vec<u32> = (0..nn as u32).collect();
        order.sort_unstable_by_key(|&k| (ground[k as usize], k));
        let ocean = nn;
        let mut uf: Vec<u32> = (0..=nn as u32).collect();
        let mut done = vec![false; nn + 1];
        done[ocean] = true;
        // Per union-find root: its node.
        let mut cnode = vec![NONE; nn + 1];
        struct W { own: Vec<u32>, own_sum: i64, ch_full: i64, ch_cnt: i64, birth: i64, children: Vec<u32>, spill: i64, alive: bool, parent: u32 }
        let mut w: Vec<W> = Vec::new();
        let cap = |x: &W, lvl: i64| x.ch_full + x.ch_cnt * (lvl - x.birth) + x.own.len() as i64 * lvl - x.own_sum;
        let mut roots: Vec<usize> = Vec::with_capacity(5);
        for &v in &order {
            let v = v as usize;
            let h = ground[v];
            let (x, y) = (v % n, v / n);
            roots.clear();
            if x == 0 || y == 0 || x == n - 1 || y == n - 1 { roots.push(find(&mut uf, ocean)) }
            let nb = |q: usize, roots: &mut Vec<usize>, uf: &mut Vec<u32>| if done[q] { let r = find(uf, q); if !roots.contains(&r) { roots.push(r) } };
            if x > 0 { nb(v - 1, &mut roots, &mut uf) }
            if x + 1 < n { nb(v + 1, &mut roots, &mut uf) }
            if y > 0 { nb(v - n, &mut roots, &mut uf) }
            if y + 1 < n { nb(v + n, &mut roots, &mut uf) }
            done[v] = true;
            let oroot = find(&mut uf, ocean);
            if roots.contains(&oroot) {
                // Everything here drains to the outlet: each hollow joining it is a root.
                for &r in roots.iter() {
                    if r == oroot { continue }
                    let id = cnode[r] as usize;
                    if cap(&w[id], h) > 0 { w[id].spill = h } else { w[id].alive = false }
                }
                for &r in roots.iter() { let o = find(&mut uf, ocean); uf[r] = o as u32 }
                uf[v] = find(&mut uf, ocean) as u32;
                continue;
            }
            if roots.is_empty() {
                w.push(W { own: vec![v as u32], own_sum: h, ch_full: 0, ch_cnt: 0, birth: h, children: vec![], spill: i64::MAX, alive: true, parent: NONE });
                cnode[v] = (w.len() - 1) as u32;
                continue;
            }
            // Order the meeting bodies by node id, so the tree doesn't depend on neighbour order.
            roots.sort_by_key(|&r| cnode[r]);
            let ids: Vec<usize> = roots.iter().map(|&r| cnode[r] as usize).collect();
            let caps: Vec<usize> = ids.iter().copied().filter(|&i| cap(&w[i], h) > 0).collect();
            let flats: Vec<usize> = ids.iter().copied().filter(|&i| cap(&w[i], h) == 0).collect();
            let target = if caps.len() >= 2 {
                let id = w.len();
                let (mut cf, mut cc) = (0, 0);
                for &c in &caps { cf += cap(&w[c], h); cc += w[c].ch_cnt + w[c].own.len() as i64; w[c].spill = h; w[c].parent = id as u32 }
                w.push(W { own: vec![], own_sum: 0, ch_full: cf, ch_cnt: cc, birth: h, children: caps.iter().map(|&c| c as u32).collect(), spill: i64::MAX, alive: true, parent: NONE });
                id
            } else if caps.len() == 1 { caps[0] } else {
                // Only flats at this height: keep the largest.
                *flats.iter().max_by_key(|&&i| (w[i].own.len(), std::cmp::Reverse(i))).unwrap()
            };
            // Flats (all their ground at h) join the target as its own samples.
            for &f in &flats {
                if f == target { continue }
                let own = std::mem::take(&mut w[f].own);
                w[target].own_sum += own.len() as i64 * h;
                w[target].own.extend(own);
                w[f].alive = false;
            }
            w[target].own.push(v as u32);
            w[target].own_sum += h;
            let r0 = roots[0];
            for &r in &roots[1..] { uf[r] = r0 as u32 }
            uf[v] = r0 as u32;
            cnode[r0] = target as u32;
        }
        // Compact: drop flats that never held anything, renumber.
        let mut map = vec![NONE; w.len()];
        let mut k = 0u32;
        for (i, x) in w.iter().enumerate() { if x.alive { map[i] = k; k += 1 } }
        let mut nodes: Vec<Node> = Vec::with_capacity(k as usize);
        for x in w.iter() {
            if !x.alive { continue }
            assert!(x.spill != i64::MAX, "every hollow spills somewhere");
            // Own samples joined in rising order, so `oz` is sorted and aligned with `own`.
            let oz: Vec<i64> = x.own.iter().map(|&s| ground[s as usize]).collect();
            assert!(oz.windows(2).all(|p| p[0] <= p[1]));
            let mut op = vec![0; oz.len() + 1];
            for i in 0..oz.len() { op[i + 1] = op[i] + oz[i] }
            let children: Vec<u32> = x.children.iter().map(|&c| map[c as usize]).collect();
            assert!(children.iter().all(|&c| c != NONE));
            nodes.push(Node {
                parent: if x.parent == NONE { NONE } else { map[x.parent as usize] }, children, birth: x.birth, spill: x.spill,
                low: x.birth, oz, op, own: x.own.clone(), ch_full: x.ch_full, ch_cnt: x.ch_cnt, low_leaf: NONE, root: NONE,
            });
        }
        // Children come before parents: lowest ground and deepest leaf upward, roots downward.
        for i in 0..nodes.len() {
            if nodes[i].children.is_empty() { nodes[i].low_leaf = i as u32; continue }
            let best = nodes[i].children.iter().copied().min_by_key(|&c| (nodes[c as usize].low, c)).unwrap();
            nodes[i].low = nodes[best as usize].low;
            nodes[i].low_leaf = nodes[best as usize].low_leaf;
        }
        for i in (0..nodes.len()).rev() {
            let p = nodes[i].parent;
            nodes[i].root = if p == NONE { i as u32 } else { nodes[p as usize].root };
        }
        Tree { n, nodes }
    }

    /// Only the lakes whose full volume is at least `min_full` (µm·samples),
    /// with all their sub-basins; smaller hollows are left to the surface water.
    pub fn keep_large(&self, min_full: i64) -> Tree {
        let nn = self.nodes.len();
        let keep: Vec<bool> = (0..nn).map(|i| self.nodes[self.nodes[i].root as usize].full() >= min_full).collect();
        let mut map = vec![NONE; nn];
        let mut k = 0u32;
        for i in 0..nn { if keep[i] { map[i] = k; k += 1 } }
        let m = |x: u32| if x == NONE { NONE } else { map[x as usize] };
        let nodes = (0..nn).filter(|&i| keep[i]).map(|i| {
            let mut nd = self.nodes[i].clone();
            nd.parent = m(nd.parent);
            nd.children = nd.children.iter().map(|&c| m(c)).collect();
            nd.low_leaf = m(nd.low_leaf);
            nd.root = m(nd.root);
            nd
        }).collect();
        Tree { n: self.n, nodes }
    }

    /// The ground with only the hollows of lakes smaller than `min_full`
    /// (µm·samples) filled to their spills (WO8: the surface the live water
    /// runs over once the small hollows are full; their water sits in them,
    /// not at the column's lowest strips).
    pub fn filled_small(&self, ground: &[i64], min_full: i64) -> Vec<i64> {
        let mut f = ground.to_vec();
        for nd in &self.nodes {
            let r = &self.nodes[nd.root as usize];
            if r.full() >= min_full { continue }
            for &s in &nd.own { f[s as usize] = r.spill }
        }
        f
    }

    /// What the hollows of lakes smaller than `min_full` hold when full, per
    /// column of `ncx` columns of `s × s` samples, µg.
    pub fn small_hold(&self, min_full: i64, ncx: usize, ncy: usize, s: usize, area: i64) -> Vec<i64> {
        let mut h = vec![0i64; ncx * ncy];
        for nd in &self.nodes {
            let r = &self.nodes[nd.root as usize];
            if r.full() >= min_full { continue }
            for (&p, &g) in nd.own.iter().zip(&nd.oz) {
                let (x, y) = (p as usize % self.n, p as usize / self.n);
                h[(y / s) * ncx + x / s] += (r.spill - g) * area;
            }
        }
        h
    }

    /// The water surface with every hollow full: should equal
    /// `terrain::fill_to_spill`.
    pub fn filled(&self, ground: &[i64]) -> Vec<i64> {
        let mut f = ground.to_vec();
        for nd in &self.nodes { let sp = self.nodes[nd.root as usize].spill; for &s in &nd.own { f[s as usize] = sp } }
        f
    }

    /// S over a whole subtree at any level (recursing below births).
    pub fn s_sub(&self, x: u32, eta: i64) -> i64 {
        let nd = &self.nodes[x as usize];
        if eta >= nd.birth { nd.s_above(eta) } else { nd.children.iter().map(|&c| self.s_sub(c, eta)).sum() }
    }
    pub fn wet_sub(&self, x: u32, eta: i64) -> i64 {
        let nd = &self.nodes[x as usize];
        if eta >= nd.birth { nd.wet_above(eta) } else { nd.children.iter().map(|&c| self.wet_sub(c, eta)).sum() }
    }
}

/// A node's part of one column: the count and sum of its descendants'
/// samples there (all below its birth), and its own samples there.
#[derive(Clone, Debug)]
struct Ent { col: u32, dcnt: i64, dsum: i64, oz: Vec<i64>, op: Vec<i64> }

impl Ent {
    #[inline]
    fn s(&self, eta: i64) -> i64 {
        let k = self.oz.partition_point(|&z| z < eta);
        self.dcnt * eta - self.dsum + k as i64 * eta - self.op[k]
    }
    #[inline]
    fn wet(&self, eta: i64) -> i64 { self.dcnt + self.oz.partition_point(|&z| z <= eta) as i64 }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PoolStats { pub merges: u64, pub splits: u64, pub overflows: u64, pub captured: i128, pub lost: i128 }

/// The level pools of one column grid.
#[derive(Clone)]
pub struct Pools {
    pub tree: Arc<Tree>,
    /// mm² per lattice sample.
    pub area: i64,
    pub ncol: usize,
    ent: Arc<Vec<Vec<Ent>>>,
    /// Per column: the nodes with own samples in it.
    touch: Arc<Vec<Vec<u32>>>,
    pub active: Vec<bool>,
    /// Volume of each active body, µg.
    pub vol: Vec<i64>,
    /// Level of each active body, µm.
    pub level: Vec<i64>,
    /// The active node over each node (itself, an ancestor), or NONE above the bodies.
    cover: Vec<u32>,
    /// Each node's water per entry of `ent`, µg (zero unless active).
    share: Vec<Vec<i64>>,
    dirty: Vec<bool>,
    dirty_list: Vec<u32>,
    pub stats: PoolStats,
    /// Columns across, and lattice samples per column side.
    ncx: usize,
    s: usize,
    /// Level out every this many exchanges (1: every step). In between, a
    /// capture that stays in one body is booked to the capturing column's
    /// share at once, so the lake is briefly stepped; any merge, split,
    /// overflow or loss levels out at once.
    pub relevel_every: u32,
    exchanges: u64,
    stale: Vec<bool>,
    stale_list: Vec<u32>,
    /// Per column: the roots of every body over it (a column with all of
    /// them full has nothing to fill).
    col_roots: Arc<Vec<Vec<u32>>>,
    /// Wall time spent in `settle`, ns: for measuring only, never read by the model.
    pub nanos: u128,
    /// Per column: what its hollows too small to be bodies hold when full
    /// (µg, dead storage as in WO5), and what they hold now.
    pub hold: Vec<i64>,
    pub small: Vec<i64>,
}

impl Pools {
    /// For a grid of `ncx × ncy` columns, each `s × s` lattice samples of
    /// `area` mm². All bodies start empty.
    pub fn new(tree: Arc<Tree>, ncx: usize, ncy: usize, s: usize, area: i64) -> Pools {
        let n = tree.n;
        assert_eq!(ncx * s, n);
        assert_eq!(ncy * s, n);
        let col = |p: u32| -> u32 { let (x, y) = (p as usize % n, p as usize / n); ((y / s) * ncx + x / s) as u32 };
        let nn = tree.nodes.len();
        // Each node's region per column (count, sum), children before parents.
        let mut region: Vec<Vec<(u32, i64, i64)>> = Vec::with_capacity(nn);
        let mut ent: Vec<Vec<Ent>> = Vec::with_capacity(nn);
        let gz = |nd: &Node, i: usize| nd.oz[i];
        for i in 0..nn {
            let nd = &tree.nodes[i];
            // Own samples by column (oz is sorted; keep it so within a column).
            let mut own: Vec<(u32, i64)> = (0..nd.own.len()).map(|k| (col(nd.own[k]), gz(nd, k))).collect();
            own.sort_unstable();
            let mut desc: Vec<(u32, i64, i64)> = Vec::new();
            for &c in &nd.children { desc.extend(region[c as usize].iter().copied()) }
            desc.sort_unstable_by_key(|e| e.0);
            let mut d2: Vec<(u32, i64, i64)> = Vec::new();
            for e in desc { if let Some(l) = d2.last_mut() { if l.0 == e.0 { l.1 += e.1; l.2 += e.2; continue } } d2.push(e) }
            let mut es: Vec<Ent> = Vec::new();
            let (mut a, mut b) = (0usize, 0usize);
            while a < d2.len() || b < own.len() {
                let ca = d2.get(a).map(|e| e.0).unwrap_or(u32::MAX);
                let cb = own.get(b).map(|e| e.0).unwrap_or(u32::MAX);
                let c = ca.min(cb);
                let (mut dcnt, mut dsum) = (0, 0);
                if ca == c { dcnt = d2[a].1; dsum = d2[a].2; a += 1 }
                let mut oz = Vec::new();
                while b < own.len() && own[b].0 == c { oz.push(own[b].1); b += 1 }
                let mut op = vec![0; oz.len() + 1];
                for k in 0..oz.len() { op[k + 1] = op[k] + oz[k] }
                es.push(Ent { col: c, dcnt, dsum, oz, op });
            }
            region.push(es.iter().map(|e| (e.col, e.dcnt + e.oz.len() as i64, e.dsum + e.op[e.oz.len()])).collect());
            ent.push(es);
        }
        let ncol = ncx * ncy;
        let mut touch = vec![Vec::new(); ncol];
        for i in 0..nn { for e in &ent[i] { if !e.oz.is_empty() { touch[e.col as usize].push(i as u32) } } }
        let mut active = vec![false; nn];
        let mut cover = vec![NONE; nn];
        for i in 0..nn { if tree.nodes[i].children.is_empty() { active[i] = true } }
        // Leaves are the bodies; their ancestors are above them.
        for i in 0..nn { if active[i] { cover[i] = i as u32 } }
        let level: Vec<i64> = tree.nodes.iter().map(|nd| nd.birth).collect();
        let share = ent.iter().map(|e| vec![0; e.len()]).collect();
        let col_roots: Vec<Vec<u32>> = touch.iter().map(|t| { let mut r: Vec<u32> = t.iter().map(|&m| tree.nodes[m as usize].root).collect(); r.sort_unstable(); r.dedup(); r }).collect();
        Pools { tree, area, ncol, ent: Arc::new(ent), touch: Arc::new(touch), active, vol: vec![0; nn], level, cover, share,
            dirty: vec![false; nn], dirty_list: vec![], stats: PoolStats::default(), ncx, s,
            relevel_every: 1, exchanges: 0, stale: vec![false; nn], stale_list: vec![], col_roots: Arc::new(col_roots), nanos: 0, hold: vec![0; ncol], small: vec![0; ncol] }
    }

    /// Starts the bodies from water standing on each lattice sample (`depth`,
    /// µm): a node is full where its whole region's surface reaches its
    /// spill; the bodies are the highest nodes whose children are all full;
    /// each holds the water its region has below its spill. That water is
    /// taken out of the columns' `m` and shared back out at the body's one
    /// level (so a lake's columns level out; the total is unchanged). Water
    /// on the slopes above a body stays live and runs in at the next step.
    pub fn init(&mut self, depth: &[i64], m: &mut [i64], dead: &mut [i64]) {
        let t = Arc::clone(&self.tree);
        let nn = t.nodes.len();
        let (n, s, ncx, a) = (t.n, self.s, self.ncx, self.area);
        let mut minsurf = vec![i64::MAX; nn];
        for i in 0..nn {
            let nd = &t.nodes[i];
            let mut v = nd.own.iter().zip(&nd.oz).map(|(&p, &g)| g + depth[p as usize]).min().unwrap_or(i64::MAX);
            for &c in &nd.children { v = v.min(minsurf[c as usize]) }
            minsurf[i] = v;
        }
        let full = |i: usize| minsurf[i] >= t.nodes[i].spill;
        for x in 0..nn { self.active[x] = false; self.vol[x] = 0; self.cover[x] = NONE; self.mark(x as u32) }
        let mut st: Vec<u32> = (0..nn as u32).filter(|&i| t.nodes[i as usize].parent == NONE).collect();
        let mut part = vec![0i64; self.ncol];
        while let Some(x) = st.pop() {
            let nd = &t.nodes[x as usize];
            if !nd.children.iter().all(|&c| full(c as usize)) { st.extend(nd.children.iter().copied()); continue }
            // A body: the water of its whole region below its spill.
            let sp = nd.spill;
            let mut v = 0i64;
            let mut q = vec![x];
            while let Some(y) = q.pop() {
                let ny = &t.nodes[y as usize];
                for (&p, &g) in ny.own.iter().zip(&ny.oz) {
                    let w = (sp.min(g + depth[p as usize]) - g).max(0) * a;
                    let (px, py) = (p as usize % n, p as usize / n);
                    part[(py / s) * ncx + px / s] += w;
                    v += w;
                }
                q.extend(ny.children.iter().copied());
            }
            self.active[x as usize] = true;
            self.vol[x as usize] = v;
            self.set_cover(x, x);
            self.level[x as usize] = self.level_of(x, v);
        }
        // `m` already holds any old shares (they are refreshed away below), so
        // only the bodies' new water comes out of it.
        for c in 0..self.ncol { dead[c] -= self.small[c]; self.small[c] = 0; m[c] -= part[c]; assert!(m[c] >= 0) }
        let list = std::mem::take(&mut self.dirty_list);
        for &x in &list { self.dirty[x as usize] = false; self.refresh(x, dead) }
        for c in 0..self.ncol {
            // The small hollows take what they hold of the rest.
            let sm = m[c].min(self.hold[c]);
            self.small[c] = sm;
            m[c] += dead[c];
            dead[c] += sm;
        }
    }

    pub fn full(&self, x: u32) -> i64 { self.area * self.tree.nodes[x as usize].full() }
    fn is_full(&self, x: u32) -> bool { self.active[x as usize] && self.vol[x as usize] == self.full(x) }
    fn mark(&mut self, x: u32) { if !self.dirty[x as usize] { self.dirty[x as usize] = true; self.dirty_list.push(x) } }
    fn set_cover(&mut self, x: u32, c: u32) {
        let mut st = vec![x];
        while let Some(y) = st.pop() { self.cover[y as usize] = c; st.extend(self.tree.nodes[y as usize].children.iter().copied()) }
    }

    /// Level of an active body from its volume: the highest η in
    /// [birth, spill] with area·S(η) ≤ volume.
    pub fn level_of(&self, x: u32, vol: i64) -> i64 {
        let nd = &self.tree.nodes[x as usize];
        let (mut lo, mut hi) = (nd.birth, nd.spill);
        while lo < hi { let mid = lo + (hi - lo + 1) / 2; if self.area as i128 * nd.s_above(mid) as i128 <= vol as i128 { lo = mid } else { hi = mid - 1 } }
        lo
    }

    /// Total water held in bodies, µg.
    pub fn total(&self) -> i128 { (0..self.vol.len()).filter(|&i| self.active[i]).map(|i| self.vol[i] as i128).sum() }

    /// Adds up to `amt` to body `x`, overflowing over saddles and merging;
    /// returns what was taken (less only if the root fills).
    fn add(&mut self, mut x: u32, mut amt: i64) -> i64 {
        let mut taken = 0;
        loop {
            let full = self.full(x);
            let put = amt.min(full - self.vol[x as usize]);
            if put > 0 { self.vol[x as usize] += put; amt -= put; taken += put; self.mark(x); self.level[x as usize] = self.level_of(x, self.vol[x as usize]) }
            if amt == 0 { return taken }
            let p = self.tree.nodes[x as usize].parent;
            if p == NONE { return taken }
            let ch = self.tree.nodes[p as usize].children.clone();
            if ch.iter().all(|&c| self.is_full(c)) {
                let mut v = 0;
                for &c in &ch { v += self.vol[c as usize]; self.active[c as usize] = false; self.vol[c as usize] = 0; self.mark(c) }
                self.active[p as usize] = true;
                self.vol[p as usize] = v;
                self.set_cover(p, p);
                self.level[p as usize] = self.level_of(p, v);
                self.mark(p);
                self.stats.merges += 1;
                x = p;
            } else {
                // Over the saddle into the sibling basin with room, deepest first.
                let sib = ch.iter().copied().filter(|&c| !self.is_full(c)).min_by_key(|&c| (self.tree.nodes[c as usize].low, c)).unwrap();
                x = self.cover[self.tree.nodes[sib as usize].low_leaf as usize];
                self.stats.overflows += 1;
            }
        }
    }

    /// Splits active `x` into its children if its volume is below the
    /// saddle they joined at, all at the level the water now stands.
    fn split(&mut self, x: u32) {
        let nd = &self.tree.nodes[x as usize];
        if nd.children.is_empty() || self.vol[x as usize] >= self.area * nd.ch_full { return }
        let ch = nd.children.clone();
        let (vol, a) = (self.vol[x as usize], self.area);
        let (mut lo, mut hi) = (nd.low, nd.birth - 1);
        let s_at = |t: &Tree, eta: i64| -> i64 { ch.iter().map(|&c| t.s_sub(c, eta)).sum() };
        while lo < hi { let mid = lo + (hi - lo + 1) / 2; if a as i128 * s_at(&self.tree, mid) as i128 <= vol as i128 { lo = mid } else { hi = mid - 1 } }
        let eta = lo;
        let vs: Vec<i64> = ch.iter().map(|&c| a * self.tree.s_sub(c, eta)).collect();
        let ws: Vec<i64> = ch.iter().map(|&c| self.tree.wet_sub(c, eta)).collect();
        let (wsum, mut rem) = (ws.iter().sum::<i64>(), vol - vs.iter().sum::<i64>());
        let r0 = rem;
        self.active[x as usize] = false;
        self.vol[x as usize] = 0;
        self.mark(x);
        self.stats.splits += 1;
        let mut give = vec![0i64; ch.len()];
        for i in 0..ch.len() { if wsum > 0 { give[i] = (r0 as i128 * ws[i] as i128 / wsum as i128) as i64; rem -= give[i] } }
        for i in 0..ch.len() { if rem == 0 { break } let room = self.full(ch[i]) - vs[i] - give[i]; let g = rem.min(room); give[i] += g; rem -= g }
        assert_eq!(rem, 0);
        for (i, &c) in ch.iter().enumerate() {
            self.active[c as usize] = true;
            self.vol[c as usize] = vs[i] + give[i];
            self.set_cover(c, c);
            self.level[c as usize] = eta.max(self.tree.nodes[c as usize].birth);
            self.mark(c);
        }
        self.cover[x as usize] = NONE;
        for &c in &ch { self.split(c) }
    }

    /// Recomputes a body's shares of its columns and adjusts `dead`.
    /// A body's level and its shares of its columns (pure, so bodies can be
    /// shared out in parallel).
    fn shares_of(&self, x: u32) -> (i64, Vec<i64>) {
        let xi = x as usize;
        let es = &self.ent[xi];
        let vol = self.vol[xi];
        let eta = self.level_of(x, vol);
        let a = self.area;
        let mut sh: Vec<i64> = es.iter().map(|e| a * e.s(eta)).collect();
        let mut rem = vol - sh.iter().sum::<i64>();
        debug_assert!(rem >= 0);
        if rem > 0 {
            let wet: Vec<i64> = es.iter().map(|e| e.wet(eta)).collect();
            let wsum: i64 = wet.iter().sum();
            let r0 = rem;
            for (w, v) in wet.iter().zip(sh.iter_mut()) { let g = (r0 as i128 * *w as i128 / wsum as i128) as i64; *v += g; rem -= g }
            for (w, v) in wet.iter().zip(sh.iter_mut()) { if rem == 0 { break } if *w > 0 { *v += rem; rem = 0 } }
            assert_eq!(rem, 0);
        }
        (eta, sh)
    }

    /// Recomputes a body's shares of its columns and adjusts `dead`.
    fn refresh(&mut self, x: u32, dead: &mut [i64]) {
        let new = if self.active[x as usize] { Some(self.shares_of(x)) } else { None };
        self.apply_shares(x, new, dead);
    }

    fn apply_shares(&mut self, x: u32, new: Option<(i64, Vec<i64>)>, dead: &mut [i64]) {
        let xi = x as usize;
        self.stale[xi] = false;
        let ent = Arc::clone(&self.ent);
        let es = &ent[xi];
        for (e, sh) in es.iter().zip(self.share[xi].iter_mut()) { dead[e.col as usize] -= *sh; *sh = 0 }
        if let Some((eta, sh)) = new {
            self.level[xi] = eta;
            for (e, v) in es.iter().zip(&sh) { dead[e.col as usize] += *v }
            self.share[xi] = sh;
        }
    }

    /// The bodies over column `c` (active covers of the nodes with samples
    /// there), with their level.
    pub fn over(&self, c: usize) -> Vec<(i64, u32)> {
        let mut v: Vec<(i64, u32)> = Vec::new();
        for &m in &self.touch[c] {
            // Above the bodies (a basin not yet joined): water on its slopes
            // runs down into its deepest hollow.
            let mut x = self.cover[m as usize];
            if x == NONE { x = self.cover[self.tree.nodes[m as usize].low_leaf as usize] }
            if !v.iter().any(|e| e.1 == x) { v.push((self.level[x as usize], x)) }
        }
        v
    }

    /// One exchange with the columns' water after a surface step: `m` is
    /// each column's water, `dead` its share of the bodies (updated).
    pub fn settle(&mut self, m: &mut [i64], dead: &mut [i64]) {
        // Water not in bodies: `dead` is the bodies' shares plus the small hollows' water.
        let mut live: Vec<i64> = (0..self.ncol).map(|c| m[c] - (dead[c] - self.small[c])).collect();
        // 1. Columns that lost water from bodies: from the highest body over them first.
        for c in 0..self.ncol {
            if live[c] >= 0 { continue }
            let mut deficit = -live[c];
            live[c] = 0;
            let mut over = self.over(c);
            over.sort_by_key(|&(l, x)| (std::cmp::Reverse(l), x));
            for (_, x) in over {
                // A body reached through a basin's slopes may hold nothing in this column.
                let Ok(k) = self.ent[x as usize].binary_search_by_key(&(c as u32), |e| e.col) else { continue };
                let take = deficit.min(self.share[x as usize][k]);
                if take == 0 { continue }
                self.vol[x as usize] -= take;
                self.share[x as usize][k] -= take;
                dead[c] -= take;
                deficit -= take;
                self.stats.lost += take as i128;
                self.mark(x);
                if deficit == 0 { break }
            }
            assert_eq!(deficit, 0, "column {c} lost more than its bodies held there");
        }
        // The small hollows fill first and hold their water (WO5's dead storage).
        for c in 0..self.ncol {
            let sm = live[c].min(self.hold[c]);
            dead[c] += sm - self.small[c];
            self.small[c] = sm;
            live[c] -= sm;
        }
        let lost: Vec<u32> = self.dirty_list.clone();
        for x in lost { if self.active[x as usize] { self.level[x as usize] = self.level_of(x, self.vol[x as usize]); self.split(x) } }
        // 2. Live water fills the bodies over its column, lowest first.
        let lazy = self.relevel_every > 1;
        let col_roots = Arc::clone(&self.col_roots);
        let ent = Arc::clone(&self.ent);
        for c in 0..self.ncol {
            if live[c] <= 0 || col_roots[c].iter().all(|&r| self.is_full(r)) { continue }
            while live[c] > 0 {
                let best = self.over(c).into_iter().filter(|&(_, x)| !self.is_full(self.tree.nodes[x as usize].root)).min();
                let Some((_, x)) = best else { break };
                let (l0, was, ev) = (self.dirty_list.len(), self.dirty[x as usize], self.stats.merges + self.stats.overflows);
                let t = self.add(x, live[c]);
                if t == 0 { break }
                live[c] -= t;
                self.stats.captured += t as i128;
                // Lazy: it stayed in x, which has a share in this column: book it there.
                if lazy && !was && self.dirty_list.len() == l0 + 1 && self.dirty_list[l0] == x && self.stats.merges + self.stats.overflows == ev {
                    if let Ok(k) = ent[x as usize].binary_search_by_key(&(c as u32), |e| e.col) {
                        self.dirty_list.pop();
                        self.dirty[x as usize] = false;
                        self.share[x as usize][k] += t;
                        dead[c] += t;
                        if !self.stale[x as usize] { self.stale[x as usize] = true; self.stale_list.push(x) }
                    }
                }
            }
        }
        self.exchanges += 1;
        if !lazy || self.exchanges % self.relevel_every as u64 == 0 {
            for x in std::mem::take(&mut self.stale_list) { if self.stale[x as usize] { self.stale[x as usize] = false; self.mark(x) } }
        }
        // 3. Share out every changed body: computed in parallel, applied in a fixed order.
        let list = std::mem::take(&mut self.dirty_list);
        let new: Vec<Option<(i64, Vec<i64>)>> = {
            use rayon::prelude::*;
            let me = &*self;
            list.par_iter().map(|&x| if me.active[x as usize] { Some(me.shares_of(x)) } else { None }).collect()
        };
        for (&x, nw) in list.iter().zip(new) { self.dirty[x as usize] = false; self.apply_shares(x, nw, dead) }
        for c in 0..self.ncol { m[c] = live[c] + dead[c] }
    }
}
