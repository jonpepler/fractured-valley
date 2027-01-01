//! Two forms of one mind (decision 8.1), behind one interface ([`Store`]):
//!
//! - **[`Runtime`]**, the form a mind runs on (the compaction lab's recommendation, 8.6):
//!   - a **species [`Base`]**, shared by every mind of the species (`Arc`): gap-coded targets
//!     (zigzag varints, WebGraph/Ligra+ style), one byte for type and a valence flag, one byte of
//!     weight (steps of 4), and link valence only where there is one (one byte, steps of 8);
//!   - a **per-mind [`Overlay`]**: dense node valence, the mind's own anchors, sparse reweights and
//!     link valences of base links, and the nodes and links the mind added itself (new places,
//!     told facts);
//!   - **sparse fast weights** (only links with a trace are stored).
//! - **[`Expanded`]**, the inspectable form for the viewer, tests and debugging: plain CSR arrays
//!   with every value spelled out. It holds exactly the same values, so the two think the same.
//!
//! [`Runtime::expand`] and [`Expanded::compile`] convert between them losslessly; tests check
//! that both forms give identical hashes tick by tick. Learning (fast weights, consolidation,
//! adding nodes and links) is done through the same interface on either form.
//!
//! A link is addressed by its [`LinkKey`]: (source, position among the source's links), with the
//! base's links first in base order, then the mind's added links in the order they were added.

use crate::graph::{link_key, link_pos, link_src, node_key, tag, Anchor, Builder, LinkKey, LINK_BITS};
use crate::think::{Edge, Form};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// One link, as either form reports it (every link, including zero-weight slots).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Link { pub key: LinkKey, pub to: u32, pub ty: u8, pub slow: i16, pub lval: i16, pub fast: i16 }
impl Link { pub fn w(&self) -> i32 { (self.slow as i32 + self.fast as i32).min(1000) } }

/// Storage of a mind, in bytes, by part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bytes {
    /// The species base (shared by every mind of a species; 0 for a form that shares nothing).
    pub shared: usize,
    /// The mind's own long-term part: overlay (or the whole expanded graph).
    pub own: usize,
    /// Fast weights (sparse in the runtime form, dense in the expanded form).
    pub fast: usize,
}

/// A form of a mind that can be thought with, read, and learnt into.
pub trait Store: Form + Clone + Send + Sync {
    fn name(&self, n: u32) -> &str;
    fn set_val(&mut self, n: u32, v: i16);
    fn anchor(&self, n: u32) -> Option<Anchor>;
    /// Where a node is anchored, if it is: `anchor(n).map(|a| a.xy())` (cost only).
    fn anchor_xy(&self, n: u32) -> Option<(i32, i32)> { self.anchor(n).map(|a| a.xy()) }
    fn set_anchor(&mut self, n: u32, a: Anchor);
    /// Round 2 (9.8): forget where a node is (a dormant thing has no anchor in the running graph).
    fn remove_anchor(&mut self, n: u32);
    /// The species' near-link weight, so a form may compute distance links rather than store
    /// them (the runtime form does; values read are the same either way).
    fn set_near(&mut self, _f: Option<fn(i32) -> i32>) {}
    /// Give back vector slack (R4 S5; capacity only, never values).
    fn trim(&mut self) {}
    /// Every link of `u`, in key order, appended to `out`.
    fn links(&self, u: u32, out: &mut Vec<Link>);
    fn link(&self, key: LinkKey) -> Link;
    fn set_slow(&mut self, key: LinkKey, w: i16);
    fn set_lval(&mut self, key: LinkKey, v: i16);
    fn set_fast(&mut self, key: LinkKey, f: i16);
    /// Non-zero fast weights in key order.
    fn fast_entries(&self) -> Vec<(LinkKey, i16)>;
    /// Apply `f` to every non-zero fast weight.
    fn map_fast(&mut self, f: &mut dyn FnMut(i16) -> i16);
    fn fast_total(&self) -> i64;
    /// A new node, with a stable key from the mind's `origin` (it is the mind's, not the species').
    fn add_node(&mut self, name: &str, val: i32, tags: u8, anchor: Option<Anchor>, origin: u64) -> u32;
    fn add_link(&mut self, u: u32, v: u32, ty: u8, w: i32, lval: i32) -> LinkKey;
    /// Round 2, stage 4: add tags to a node of the mind's own (never a shared base node).
    fn add_tags(&mut self, n: u32, tags: u8);
    fn bytes(&self) -> Bytes;
    fn link_count(&self) -> usize;
    /// How many of `u`'s links came from the species base (the rest are the mind's own).
    fn base_degree(&self, u: u32) -> usize;
    /// Remove one of the mind's own links (never a base link). The links after it on the same
    /// node move down one position, so their keys (and fast weights) move with them.
    fn remove_link(&mut self, key: LinkKey);
    /// Nodes that have links of the mind's own, in id order.
    fn own_sources(&self) -> Vec<u32> { (0..self.len() as u32).filter(|&u| self.links_vec(u).len() > self.base_degree(u)).collect() }

    fn slow(&self, key: LinkKey) -> i16 { self.link(key).slow }
    fn fast(&self, key: LinkKey) -> i16 { self.link(key).fast }
    fn links_vec(&self, u: u32) -> Vec<Link> { let mut v = vec![]; self.links(u, &mut v); v }
    /// The target of every link of `u` (zero-weight slots included), in key order: `links`
    /// without the weights (cost only).
    fn targets(&self, u: u32, f: &mut dyn FnMut(u32)) { for l in self.links_vec(u) { f(l.to); } }
    /// Equal stamps mean the same nodes and links (weights aside); `None`: no such stamp.
    fn topo_stamp(&self) -> Option<(u64, u64)> { None }
    /// The first link u → v of a type.
    fn find(&self, u: u32, v: u32, ty: u8) -> Option<LinkKey> { self.links_vec(u).into_iter().find(|l| l.to == v && l.ty == ty).map(|l| l.key) }
    fn id(&self, name: &str) -> u32 { (0..self.len() as u32).find(|&n| self.name(n) == name).unwrap_or_else(|| panic!("no node {name}")) }
    /// Every slow weight, in key order (for checking that nothing changed).
    fn slow_all(&self) -> Vec<i16> { (0..self.len() as u32).flat_map(|u| self.links_vec(u).into_iter().map(|l| l.slow)).collect() }
    /// The mind's long-term contents as a form-independent hash: every node (valence, tags, key,
    /// anchor) and every link (target, type, slow, valence, fast), in id and key order.
    fn hash_into<H: Hasher>(&self, h: &mut H) where Self: Sized {
        let n = self.len();
        n.hash(h);
        let mut ls = vec![];
        for u in 0..n as u32 {
            self.val(u).hash(h); self.tags(u).hash(h); self.key(u).hash(h); self.anchor(u).hash(h);
            ls.clear(); self.links(u, &mut ls);
            ls.len().hash(h);
            for l in &ls { (l.to, l.ty, l.slow, l.lval, l.fast).hash(h); }
        }
    }
}

// ------------------------------------------------------------------------------------- sparse

/// A sorted sparse map from link key to a value (no zero values for fast weights; values that
/// differ from the base for overrides).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Sparse { pub keys: Vec<LinkKey>, pub vals: Vec<i16> }
impl Sparse {
    #[inline] pub fn get(&self, k: LinkKey) -> Option<i16> { self.keys.binary_search(&k).ok().map(|i| self.vals[i]) }
    pub fn set(&mut self, k: LinkKey, v: Option<i16>) {
        match (self.keys.binary_search(&k), v) {
            (Ok(i), Some(v)) => self.vals[i] = v,
            (Ok(i), None) => { self.keys.remove(i); self.vals.remove(i); }
            (Err(i), Some(v)) => { self.keys.insert(i, k); self.vals.insert(i, v); }
            (Err(_), None) => {}
        }
    }
    /// First index at or after the first link of `u`.
    #[inline] pub fn start(&self, u: u32) -> usize { self.keys.partition_point(|&k| k < (u as u64) << LINK_BITS) }
    pub fn len(&self) -> usize { self.keys.len() }
    pub fn is_empty(&self) -> bool { self.keys.is_empty() }
    /// As held: a u64 key and an i16 value, 10 bytes an entry (capacity slack not counted;
    /// a packed (u32, u16, i16) record would be 8).
    pub fn bytes(&self) -> usize { self.keys.len() * 10 }
}

// ------------------------------------------------------------------------------------- base

/// A species' shared founding graph, compiled: gap-coded, u8 weights, sparse link valence.
#[derive(Debug)]
pub struct Base {
    /// Byte offset of each node's links in `stream` (n + 1).
    pub offsets: Vec<u32>,
    pub stream: Vec<u8>,
    /// Founding node valence (each mind copies it into its dense overlay valence).
    pub val: Vec<i16>,
    pub tags: Vec<u8>,
    pub keys: Vec<u32>,
    /// Founding anchors (each mind copies them: anchors move with what the mind sees).
    pub anchors: Vec<(u32, Anchor)>,
    /// Debug labels only.
    pub names: Vec<String>,
    pub links: usize,
    /// Think v2: the same links sorted heaviest first with weight sums, built on first use.
    pub sorted: std::sync::OnceLock<crate::think2::SortedBase>,
}

/// One decoded base link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BaseLink { pub to: u32, pub ty: u8, pub w: i16, pub lval: i16 }

/// Weights are stored in steps of 4, rounded to nearest (0..1000 → 0..250).
#[inline] pub fn quant_w(w: i16) -> i16 { ((w as i32 + 2) / 4 * 4).clamp(0, 1000) as i16 }
/// Link valence is stored in steps of 8, rounded toward zero.
#[inline] pub fn quant_v(v: i16) -> i16 { (v / 8) * 8 }

impl Base {
    /// Compile a founding graph. Weights are quantised (`quant_w`, `quant_v`).
    pub fn compile(mut b: Builder) -> Base { b.canonical(); Self::compile_ordered(b) }
    /// Compile links in the order given (grouped by source), without sorting or merging them, so
    /// every link keeps its position (and so its `LinkKey`).
    pub fn compile_ordered(mut b: Builder) -> Base {
        b.anchors.sort_by_key(|a| a.0);
        assert!(b.links.windows(2).all(|w| w[0].0 <= w[1].0), "links must be grouped by source");
        let n = b.len();
        let mut offsets = vec![0u32; n + 1];
        let mut stream = vec![];
        let mut li = 0;
        for u in 0..n as u32 {
            let mut prev = u as i64;
            let first = li;
            while li < b.links.len() && b.links[li].0 == u {
                // A link key holds the position in LINK_BITS bits.
                assert!(li - first < 1 << LINK_BITS, "node {u} has more than {} links", 1u32 << LINK_BITS);
                let (_, t, ty, w, v) = b.links[li];
                let gap = t as i64 - prev;
                prev = t as i64;
                let mut z = ((gap << 1) ^ (gap >> 63)) as u64;
                loop { let x = (z & 127) as u8; z >>= 7; if z == 0 { stream.push(x); break; } stream.push(x | 128); }
                let lv = (quant_v(v) / 8) as i8;
                stream.push((ty << 1) | (lv != 0) as u8);
                stream.push((quant_w(w) / 4) as u8);
                if lv != 0 { stream.push(lv as u8); }
                li += 1;
            }
            offsets[u as usize + 1] = stream.len() as u32;
        }
        Base { offsets, stream, val: b.val, tags: b.tags, keys: b.keys, anchors: b.anchors, names: b.names, links: b.links.len(), sorted: Default::default() }
    }
    pub fn len(&self) -> usize { self.val.len() }
    pub fn is_empty(&self) -> bool { self.val.is_empty() }
    /// Decode node `u`'s links, calling `f(position, link)`.
    #[inline]
    pub fn decode(&self, u: u32, mut f: impl FnMut(usize, BaseLink)) {
        let (mut i, end) = (self.offsets[u as usize] as usize, self.offsets[u as usize + 1] as usize);
        let s = &self.stream;
        let mut prev = u as i64;
        let mut k = 0;
        while i < end {
            let (mut z, mut shift) = (0u64, 0);
            loop { let b = s[i]; i += 1; z |= ((b & 127) as u64) << shift; shift += 7; if b < 128 { break; } }
            prev += (z >> 1) as i64 ^ -((z & 1) as i64);
            let b = s[i]; i += 1;
            let w = s[i] as i16 * 4; i += 1;
            let lval = if b & 1 != 0 { let v = s[i] as i8 as i16 * 8; i += 1; v } else { 0 };
            f(k, BaseLink { to: prev as u32, ty: b >> 1, w, lval });
            k += 1;
        }
    }
    pub fn degree(&self, u: u32) -> usize { if u as usize >= self.len() { return 0; } let mut d = 0; self.decode(u, |_, _| d += 1); d }
    pub fn base_link(&self, u: u32, k: usize) -> Option<BaseLink> {
        if u as usize >= self.len() { return None; }
        let mut out = None;
        self.decode(u, |j, l| if j == k { out = Some(l) });
        out
    }
    /// Shared bytes: offsets, stream, valence, tags, keys, anchors (names are debug only).
    pub fn bytes(&self) -> usize {
        self.offsets.len() * 4 + self.stream.len() + self.val.len() * 2 + self.tags.len() + self.keys.len() * 4 + self.anchors.len() * std::mem::size_of::<(u32, Anchor)>()
    }
}

// ------------------------------------------------------------------------------------- overlay

/// A link the mind added itself (from a base node or one of its own).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Added { pub src: u32, pub to: u32, pub ty: u8, pub w: i16, pub lval: i16 }

/// Targets of the mind's own links: two bytes while every node id fits, four after.
#[derive(Clone, Debug)]
enum Targets { N(Vec<u16>), W(Vec<u32>) }
impl Default for Targets { fn default() -> Self { Targets::N(vec![]) } }
impl Targets {
    #[inline] fn get(&self, i: usize) -> u32 { match self { Targets::N(v) => v[i] as u32, Targets::W(v) => v[i] } }
    fn insert(&mut self, i: usize, t: u32) {
        if let Targets::N(v) = self { if t >= u16::MAX as u32 { *self = Targets::W(v.iter().map(|&x| x as u32).collect()); } }
        match self { Targets::N(v) => v.insert(i, t as u16), Targets::W(v) => v.insert(i, t) }
    }
    fn remove(&mut self, i: usize) { match self { Targets::N(v) => { v.remove(i); } Targets::W(v) => { v.remove(i); } } }
    fn bytes(&self) -> usize { match self { Targets::N(v) => v.len() * 2, Targets::W(v) => v.len() * 4 } }
    fn shrink(&mut self) { match self { Targets::N(v) => v.shrink_to_fit(), Targets::W(v) => v.shrink_to_fit() } }
}

/// The type byte's flag: this link's weight and valence are stored (in `OwnLinks::vals`). Without
/// it the link is a distance link whose weight is the near formula over its two anchors as they
/// stand, with valence 0 (`Overlay::near_w`).
const EXPLICIT: u8 = 0x80;

/// The links a mind added itself, grouped by source, each source's in the order they were added
/// (so a link's position, and its key, are as in a flat list sorted by source). A distance link
/// (`NEAR`) whose weight is exactly what the near formula gives from its two anchors now, with no
/// valence, keeps only its target and type: the weight is computed when read. Every other link
/// keeps its weight and valence. Which links are computed is encoding only: never hashed or saved
/// (a checkpoint holds every link's values, as before), and every read gives the stored value.
#[derive(Clone, Debug, Default)]
pub struct OwnLinks {
    /// Per node `u`: its links are at `start[u]..start[u + 1]` (dense over nodes; grown on use).
    start: Vec<u32>,
    /// Per node `u`: the index in `vals` of its first stored link.
    vstart: Vec<u32>,
    to: Targets,
    /// Link type, and `EXPLICIT`.
    ty: Vec<u8>,
    /// (weight, valence) of the stored links, in link order.
    vals: Vec<(i16, i16)>,
    /// Per node: computed links into it (so an anchor that moves knows whether any link elsewhere
    /// depends on it).
    imp_in: Vec<u32>,
}
impl OwnLinks {
    pub fn len(&self) -> usize { self.ty.len() }
    pub fn is_empty(&self) -> bool { self.ty.is_empty() }
    /// Links computed from the formula, and stored.
    pub fn counts(&self) -> (usize, usize) { (self.ty.len() - self.vals.len(), self.vals.len()) }
    #[inline] pub fn range(&self, u: u32) -> std::ops::Range<usize> {
        let u = u as usize;
        if u + 1 >= self.start.len() { let e = self.start.last().copied().unwrap_or(0) as usize; return e..e; }
        self.start[u] as usize..self.start[u + 1] as usize
    }
    fn grow(&mut self, n: usize) {
        if self.start.len() < n + 1 {
            let (e, ve) = (self.start.last().copied().unwrap_or(0), self.vstart.last().copied().unwrap_or(0));
            self.start.resize(n + 1, e); self.vstart.resize(n + 1, ve);
        }
        if self.imp_in.len() < n { self.imp_in.resize(n, 0); }
    }
    /// The index in `vals` of global link `i` of node `u` (which must be stored).
    fn vix(&self, u: u32, i: usize) -> usize {
        let r = self.range(u);
        self.vstart[u as usize] as usize + self.ty[r.start..i].iter().filter(|&&t| t & EXPLICIT != 0).count()
    }
    /// Bytes as held: the per-node offsets, two or four bytes of target and one of type a link,
    /// four of values a stored link.
    pub fn bytes(&self) -> usize { (self.start.len() + self.vstart.len() + self.imp_in.len()) * 4 + self.to.bytes() + self.ty.len() + self.vals.len() * 4 }
    pub fn shrink(&mut self) { self.start.shrink_to_fit(); self.vstart.shrink_to_fit(); self.to.shrink(); self.ty.shrink_to_fit(); self.vals.shrink_to_fit(); self.imp_in.shrink_to_fit(); }
}

/// A node's anchor position, if it has one (`Overlay::xy`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Xy { x: i16, y: i16, on: bool }

/// Squared distances (as `mind::dist` takes them) that the near table covers.
const NEAR_TAB: usize = 1 << 14;
/// The near formula over every squared distance below `NEAR_TAB`: f(isqrt(d²)), built once per
/// formula and shared.
fn near_table(f: fn(i32) -> i32) -> &'static [i16] {
    static TABLES: std::sync::Mutex<Vec<(usize, &'static [i16])>> = std::sync::Mutex::new(Vec::new());
    let mut t = TABLES.lock().unwrap();
    if let Some(&(_, tab)) = t.iter().find(|x| x.0 == f as usize) { return tab; }
    let tab: &'static [i16] = Box::leak((0..NEAR_TAB as u32).map(|d2| f(d2.isqrt() as i32) as i16).collect::<Vec<_>>().into_boxed_slice());
    t.push((f as usize, tab));
    tab
}

/// One mind's difference from its species base.
#[derive(Clone, Debug, Default)]
pub struct Overlay {
    /// Node valence, dense, for every node (base and own).
    pub val: Vec<i16>,
    /// The mind's anchors (where it believes its places and things are), sorted by node.
    pub anchors: Vec<(u32, Anchor)>,
    /// Slow weights of base links that differ from the base.
    pub slow: Sparse,
    /// Link valences of base links that differ from the base.
    pub lval: Sparse,
    /// Nodes the mind added: tags and stable key (valence is in `val`). Ids follow the base's.
    pub new_tags: Vec<u8>,
    pub new_keys: Vec<u32>,
    pub new_names: Vec<String>,
    /// Added links, by source; among one source, in the order they were added.
    pub added: OwnLinks,
    /// The species' near-link weight by distance in cells (`Species::near_weight`), if its distance
    /// links may be computed rather than stored. Set when the mind is made; not state.
    pub near: Option<fn(i32) -> i32>,
    /// `near` by squared distance, for squared distances below `NEAR_TAB` (shared by every mind
    /// with the same formula).
    near_tab: Option<&'static [i16]>,
    /// Each node's anchor position, dense (derived from `anchors`; kept with it).
    xy: Vec<Xy>,
    /// (Shadow builds) the added links as the flat list they were, kept beside `added` and checked
    /// against it on every read.
    #[cfg(feature = "shadow")]
    pub shadow: Vec<Added>,
}
impl Overlay {
    /// Bytes as stored (names are debug only): 2 per node of valence, anchors, 10 per sparse
    /// entry (as held), 5 per own node, and the added links as held (`OwnLinks::bytes`).
    pub fn bytes(&self) -> usize {
        self.val.len() * 2 + self.anchors.len() * std::mem::size_of::<(u32, Anchor)>() + self.slow.bytes() + self.lval.bytes()
            + self.new_tags.len() * 5 + self.added.bytes() + self.xy.len() * std::mem::size_of::<Xy>()
    }
    #[inline] pub fn anchor(&self, n: u32) -> Option<Anchor> { self.anchors.binary_search_by_key(&n, |a| a.0).ok().map(|i| self.anchors[i].1) }
    #[inline] fn pos(&self, n: u32) -> Option<(i32, i32)> { self.xy.get(n as usize).filter(|p| p.on).map(|p| (p.x as i32, p.y as i32)) }
    /// Rebuild the dense positions from `anchors` (after they were set wholesale).
    pub fn sync_xy(&mut self) {
        self.xy.clear();
        if let Some(&(n, _)) = self.anchors.last() { self.xy.resize(n as usize + 1, Xy::default()); }
        for &(n, a) in &self.anchors { let (x, y) = a.xy(); self.xy[n as usize] = Xy { x: x as i16, y: y as i16, on: true }; }
    }
    /// The near formula between two positions, exactly as `Mind::link_near` computes it.
    #[inline] fn formula(&self, (ax, ay): (i32, i32), (bx, by): (i32, i32)) -> i16 {
        let d2 = crate::mind::d2(ax, ay, bx, by) as u32;
        match self.near_tab { Some(t) if (d2 as usize) < NEAR_TAB => t[d2 as usize], _ => (self.near.unwrap())((d2.isqrt()) as i32) as i16 }
    }
    /// The near formula's weight between two nodes' anchors as they stand (as `Mind::link_near`
    /// computes it), if both have one and this mind computes distance links.
    #[inline] pub fn near_w(&self, a: u32, b: u32) -> Option<i16> {
        self.near?;
        Some(self.formula(self.pos(a)?, self.pos(b)?))
    }
    /// Use (or stop using) a near formula: every added link is classified afresh.
    pub fn set_near(&mut self, f: Option<fn(i32) -> i32>) {
        let all = self.added_vec();
        self.near = f;
        self.near_tab = f.map(near_table);
        self.sync_xy();
        self.set_added(&all);
    }
    /// Would this link be computed (rather than stored)?
    #[inline] fn computes(&self, src: u32, to: u32, ty: u8, w: i16, lval: i16) -> bool {
        ty == crate::graph::lt::NEAR && lval == 0 && self.near.is_some() && self.near_w(src, to) == Some(w)
    }
    /// Global own link `i` (of node `u`).
    #[inline] fn own_at(&self, u: u32, i: usize) -> Added {
        let a = &self.added;
        let (to, t) = (a.to.get(i), a.ty[i]);
        if t & EXPLICIT != 0 { let (w, lval) = a.vals[a.vix(u, i)]; Added { src: u, to, ty: t & !EXPLICIT, w, lval } }
        else { Added { src: u, to, ty: t, w: self.near_w(u, to).expect("a computed link has both anchors"), lval: 0 } }
    }
    /// Node `u`'s own links in order, each as its values.
    #[inline] pub fn own_links(&self, u: u32, mut f: impl FnMut(Added)) {
        let r = self.added.range(u);
        if r.is_empty() { return; }
        let a = &self.added;
        let mut vi = a.vstart[u as usize] as usize;
        // (The source's anchor once, for its computed links.)
        let here = self.pos(u);
        for i in r {
            let (to, t) = (a.to.get(i), a.ty[i]);
            if t & EXPLICIT != 0 { let (w, lval) = a.vals[vi]; vi += 1; f(Added { src: u, to, ty: t & !EXPLICIT, w, lval }); }
            else {
                let w = self.formula(here.expect("a computed link has both anchors"), self.pos(to).expect("a computed link has both anchors"));
                f(Added { src: u, to, ty: t, w, lval: 0 });
            }
        }
    }
    /// How many links `u` added.
    #[inline] pub fn own_degree(&self, u: u32) -> usize { self.added.range(u).len() }
    /// Every added link in order (source, then position): the list as it was held before
    /// distance links were computed.
    pub fn added_vec(&self) -> Vec<Added> {
        let mut v = Vec::with_capacity(self.added.len());
        for u in 0..self.added.start.len().saturating_sub(1) as u32 { self.own_links(u, |a| v.push(a)); }
        v
    }
    pub fn added_len(&self) -> usize { self.added.len() }
    /// Sources with links of their own, in id order.
    pub fn own_sources(&self) -> Vec<u32> {
        let s = &self.added.start;
        (0..s.len().saturating_sub(1)).filter(|&u| s[u + 1] > s[u]).map(|u| u as u32).collect()
    }
    /// Append a link after `u`'s others (returns its index among `u`'s own links).
    pub fn push_own(&mut self, a: Added) -> usize {
        let comp = self.computes(a.src, a.to, a.ty, a.w, a.lval);
        let u = a.src as usize;
        let o = &mut self.added;
        o.grow(u.max(a.to as usize) + 1);
        let i = o.start[u + 1] as usize;
        let j = i - o.start[u] as usize;
        o.to.insert(i, a.to);
        if comp { o.ty.insert(i, a.ty); o.imp_in[a.to as usize] += 1; }
        else {
            o.ty.insert(i, a.ty | EXPLICIT);
            let q = o.vstart[u + 1] as usize;
            o.vals.insert(q, (a.w, a.lval));
            for x in &mut o.vstart[u + 1..] { *x += 1; }
        }
        for x in &mut o.start[u + 1..] { *x += 1; }
        #[cfg(feature = "shadow")] { let e = self.shadow.partition_point(|x| x.src <= a.src); self.shadow.insert(e, a); }
        j
    }
    /// Set the values of `u`'s own link `j`.
    pub fn set_own(&mut self, u: u32, j: usize, w: i16, lval: i16) {
        let i = self.added.range(u).start + j;
        let (to, t) = (self.added.to.get(i), self.added.ty[i]);
        let ty = t & !EXPLICIT;
        let comp = self.computes(u, to, ty, w, lval);
        let was = t & EXPLICIT == 0;
        let o = &mut self.added;
        match (was, comp) {
            (true, true) => {}
            (false, false) => { let q = o.vix(u, i); o.vals[q] = (w, lval); }
            (false, true) => {
                let q = o.vix(u, i);
                o.vals.remove(q); o.ty[i] = ty; o.imp_in[to as usize] += 1;
                for x in &mut o.vstart[u as usize + 1..] { *x -= 1; }
            }
            (true, false) => {
                let q = o.vix(u, i);
                o.vals.insert(q, (w, lval)); o.ty[i] = ty | EXPLICIT; o.imp_in[to as usize] -= 1;
                for x in &mut o.vstart[u as usize + 1..] { *x += 1; }
            }
        }
        #[cfg(feature = "shadow")] { let s = self.shadow.partition_point(|x| x.src < u); self.shadow[s + j].w = w; self.shadow[s + j].lval = lval; }
    }
    /// Remove `u`'s own link `j`.
    pub fn remove_own(&mut self, u: u32, j: usize) {
        let i = self.added.range(u).start + j;
        let o = &mut self.added;
        let t = o.ty[i];
        if t & EXPLICIT != 0 { let q = o.vix(u, i); o.vals.remove(q); for x in &mut o.vstart[u as usize + 1..] { *x -= 1; } }
        else { o.imp_in[o.to.get(i) as usize] -= 1; }
        o.to.remove(i); o.ty.remove(i);
        for x in &mut o.start[u as usize + 1..] { *x -= 1; }
        #[cfg(feature = "shadow")] { let s = self.shadow.partition_point(|x| x.src < u); self.shadow.remove(s + j); }
    }
    /// Store (rather than compute) global own link `i` of `u`, at the value it has now.
    fn pin(&mut self, u: u32, i: usize) {
        let a = self.own_at(u, i);
        let o = &mut self.added;
        let q = o.vix(u, i);
        o.vals.insert(q, (a.w, a.lval)); o.ty[i] |= EXPLICIT; o.imp_in[a.to as usize] -= 1;
        for x in &mut o.vstart[u as usize + 1..] { *x += 1; }
    }
    /// Before node `n`'s anchor changes or goes: every computed link from or into it is stored at
    /// the value it has now, so no link's weight moves with the anchor. (Relinking a moved place
    /// writes its distance links afresh, and those that fit the formula then are computed again.)
    fn pin_touching(&mut self, n: u32) {
        let mut near: Vec<u32> = vec![];
        for i in self.added.range(n) { near.push(self.added.to.get(i)); if self.added.ty[i] & EXPLICIT == 0 { self.pin(n, i); } }
        if self.added.imp_in.get(n as usize).copied().unwrap_or(0) == 0 { return; }
        // (Distance links come in pairs, so the links back from n's own targets first; then any
        // other source, if a computed link into n is still unaccounted for.)
        near.sort_unstable(); near.dedup();
        for &u in &near {
            if u == n { continue; }
            for i in self.added.range(u) { if self.added.ty[i] & EXPLICIT == 0 && self.added.to.get(i) == n { self.pin(u, i); } }
            if self.added.imp_in[n as usize] == 0 { return; }
        }
        for u in 0..self.added.start.len().saturating_sub(1) as u32 {
            if u == n { continue; }
            for i in self.added.range(u) { if self.added.ty[i] & EXPLICIT == 0 && self.added.to.get(i) == n { self.pin(u, i); } }
            if self.added.imp_in[n as usize] == 0 { break; }
        }
    }
    pub fn set_anchor(&mut self, n: u32, a: Anchor) {
        match self.anchors.binary_search_by_key(&n, |a| a.0) {
            Ok(i) => { if self.anchors[i].1.xy() != a.xy() { self.pin_touching(n); } self.anchors[i].1 = a }
            Err(i) => self.anchors.insert(i, (n, a)),
        }
        if self.xy.len() <= n as usize { self.xy.resize(n as usize + 1, Xy::default()); }
        let (x, y) = a.xy();
        self.xy[n as usize] = Xy { x: x as i16, y: y as i16, on: true };
    }
    pub fn remove_anchor(&mut self, n: u32) {
        if let Ok(i) = self.anchors.binary_search_by_key(&n, |a| a.0) { self.pin_touching(n); self.anchors.remove(i); self.xy[n as usize].on = false; }
    }
    /// (Shadow builds) check `u`'s links against the flat list.
    #[cfg(feature = "shadow")]
    pub fn shadow_check(&self, u: u32) {
        let s = self.shadow.partition_point(|x| x.src < u);
        let e = self.shadow.partition_point(|x| x.src <= u);
        let mut got = vec![]; self.own_links(u, |a| got.push(a));
        assert_eq!(&got[..], &self.shadow[s..e], "shadow: node {u}'s own links differ");
    }
    #[cfg(feature = "shadow")]
    pub fn shadow_check_all(&self) { assert_eq!(self.added_vec(), self.shadow, "shadow: own links differ"); }
    /// Read the added links of a checkpoint (or any list in source order), classifying each by the
    /// anchors already in place.
    pub fn set_added(&mut self, list: &[Added]) {
        self.added = OwnLinks::default();
        #[cfg(feature = "shadow")] { self.shadow.clear(); }
        // (The list is in source order, so each link goes after all the others: laid out in one
        // pass, where `push_own` would move every later node's offsets for each link.)
        let Some(n) = list.iter().map(|a| a.src.max(a.to) as usize + 1).max() else { return };
        let mut o = OwnLinks { start: Vec::with_capacity(n + 1), vstart: Vec::with_capacity(n + 1), imp_in: vec![0; n], ..Default::default() };
        let mut it = list.iter().peekable();
        for u in 0..=n {
            o.start.push(o.ty.len() as u32); o.vstart.push(o.vals.len() as u32);
            while let Some(a) = it.next_if(|a| a.src as usize == u) {
                o.to.insert(o.ty.len(), a.to);
                if self.computes(a.src, a.to, a.ty, a.w, a.lval) { o.ty.push(a.ty); o.imp_in[a.to as usize] += 1; }
                else { o.ty.push(a.ty | EXPLICIT); o.vals.push((a.w, a.lval)); }
            }
        }
        self.added = o;
        #[cfg(feature = "shadow")] { self.shadow = list.to_vec(); }
    }
}
impl PartialEq for Overlay {
    fn eq(&self, o: &Overlay) -> bool {
        self.val == o.val && self.anchors == o.anchors && self.slow == o.slow && self.lval == o.lval && self.new_tags == o.new_tags && self.new_keys == o.new_keys
            && self.new_names == o.new_names && self.added_vec() == o.added_vec()
    }
}
impl Eq for Overlay {}
impl Hash for Overlay {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.val.hash(h); self.anchors.hash(h); self.slow.hash(h); self.lval.hash(h); self.new_tags.hash(h); self.new_keys.hash(h); self.new_names.hash(h); self.added_vec().hash(h);
    }
}

// ------------------------------------------------------------------------------------- runtime

/// The form a mind runs on: the shared species base, the mind's overlay, sparse fast weights.
///
/// `cache` is think v2's compiled form of the overlay (derived state: never hashed, rebuilt node
/// by node as links change).
#[derive(Clone, Debug)]
pub struct Runtime { pub base: Arc<Base>, pub ov: Overlay, pub fast: Sparse, pub cache: crate::think2::Compiled }

impl Runtime {
    /// A new mind of a species, exactly its founding graph.
    pub fn new(base: Arc<Base>) -> Runtime {
        let mut ov = Overlay { val: base.val.clone(), anchors: base.anchors.clone(), ..Default::default() };
        ov.sync_xy();
        Runtime { base, ov, fast: Sparse::default(), cache: crate::think2::Compiled::new() }
    }
    /// Which of `u`'s added links link `k` of `u` is (it must be one of them).
    fn added_index(&self, u: u32, k: usize) -> usize {
        let j = k.checked_sub(self.base.degree(u)).expect("not an added link");
        assert!(j < self.ov.own_degree(u), "link key past the end of node {u}'s links");
        j
    }
    /// Expand into the inspectable form (every value spelled out).
    pub fn expand(&self) -> Expanded {
        let n = self.len();
        let mut e = Expanded { nbase: self.base.len(), offsets: vec![0], base_deg: vec![], val: self.ov.val.clone(), tags: vec![], keys: vec![], anchors: self.ov.anchors.clone(),
            names: vec![], targets: vec![], ltype: vec![], slow: vec![], lval: vec![], fast: vec![] };
        let mut ls = vec![];
        for u in 0..n as u32 {
            e.tags.push(self.tags(u)); e.keys.push(self.key(u)); e.names.push(self.name(u).to_string());
            e.base_deg.push(self.base.degree(u) as u32);
            ls.clear(); self.links(u, &mut ls);
            for l in &ls { e.targets.push(l.to); e.ltype.push(l.ty); e.slow.push(l.slow); e.lval.push(l.lval); e.fast.push(l.fast); }
            e.offsets.push(e.targets.len() as u32);
        }
        e
    }
    /// Fold this mind's whole overlay into a new base of its own (a recompile). Every link keeps
    /// its position, so fast weights stay on their links. Lossless only up to the base's
    /// quantisation (weights in steps of 4, link valence in steps of 8).
    pub fn recompile(&self, origin: u64) -> Runtime {
        let ex = self.expand();
        let mut b = Builder::new(origin);
        for u in 0..ex.len() { b.names.push(ex.names[u].clone()); b.val.push(ex.val[u]); b.tags.push(ex.tags[u]); b.keys.push(ex.keys[u]); }
        b.anchors = ex.anchors.clone();
        for u in 0..ex.len() as u32 { for l in ex.range(u) { b.links.push((u, ex.targets[l], ex.ltype[l], ex.slow[l], ex.lval[l])); } }
        let mut r = Runtime::new(Arc::new(Base::compile_ordered(b)));
        for (k, v) in self.fast.keys.iter().zip(&self.fast.vals) { r.fast.set(*k, Some(*v)); }
        r
    }
    /// At least the number of `u`'s links (a base link takes 3 or more bytes of the stream), so
    /// one reservation serves `links` and `edges` (cost only).
    #[inline] fn degree_bound(&self, u: u32) -> usize {
        let b = if (u as usize) < self.base.len() { (self.base.offsets[u as usize + 1] - self.base.offsets[u as usize]) as usize / 3 } else { 0 };
        b + self.ov.own_degree(u)
    }
    /// Does node `u` differ from the base (or is it the mind's own)? Then v2 keeps a patch for it.
    fn differs(&self, u: u32) -> bool {
        if u as usize >= self.base.len() { return true; }
        let (lo, hi) = ((u as u64) << LINK_BITS, ((u as u64) + 1) << LINK_BITS);
        let has = |sp: &Sparse| { let i = sp.start(u); i < sp.keys.len() && sp.keys[i] >= lo && sp.keys[i] < hi };
        has(&self.ov.slow) || has(&self.ov.lval) || has(&self.fast) || self.ov.own_degree(u) > 0
    }
    fn compile_node(&self, c: &mut crate::think2::Inner, u: u32, buf: &mut Vec<Edge>, scratch: &mut Vec<(crate::think2::CEdge, u16)>) {
        if self.differs(u) {
            buf.clear(); self.edges(u, buf);
            crate::think2::Patch::compile_into(self, buf, scratch, c, u, u as usize >= self.base.len());
        } else { c.set(u, None); }
        c.recompiled += 1;
    }
    /// Bring think v2's compiled overlay up to date (every node the first time, then the dirty ones).
    pub fn refresh(&self, c: &mut crate::think2::Inner) {
        let (mut buf, mut scratch) = (vec![], vec![]);
        let n = self.len();
        if !c.ready {
            c.patch_of.clear(); c.patch_of.resize(n, crate::think2::NONE); c.patches.clear(); c.free.clear();
            for u in 0..n as u32 { self.compile_node(c, u, &mut buf, &mut scratch); }
            c.ready = true; c.dirty.clear(); c.is_dirty.clear(); c.is_dirty.resize(n, false);
        } else if !c.dirty.is_empty() {
            let d = std::mem::take(&mut c.dirty);
            for &u in &d { c.is_dirty[u as usize] = false; if (u as usize) < n { self.compile_node(c, u, &mut buf, &mut scratch); } }
            let mut d = d; d.clear(); c.dirty = d;
        }
        if c.patch_of.len() < n { c.patch_of.resize(n, crate::think2::NONE); }
        c.refreshes += 1;
    }
}

impl Form for Runtime {
    fn len(&self) -> usize { self.ov.val.len() }
    #[inline] fn val(&self, n: u32) -> i32 { self.ov.val[n as usize] as i32 }
    #[inline] fn tags(&self, n: u32) -> u8 { let b = &self.base; if (n as usize) < b.len() { b.tags[n as usize] } else { self.ov.new_tags[n as usize - b.len()] } }
    #[inline] fn key(&self, n: u32) -> u32 { let b = &self.base; if (n as usize) < b.len() { b.keys[n as usize] } else { self.ov.new_keys[n as usize - b.len()] } }
    #[inline]
    fn edges(&self, u: u32, out: &mut Vec<Edge>) {
        out.reserve(self.degree_bound(u));
        let (mut is, mut il, mut iff) = (self.ov.slow.start(u), self.ov.lval.start(u), self.fast.start(u));
        let (sk, lk, fk) = (&self.ov.slow.keys, &self.ov.lval.keys, &self.fast.keys);
        let mut deg = 0;
        if (u as usize) < self.base.len() {
            self.base.decode(u, |k, b| {
                let key = link_key(u, k);
                let mut w = b.w as i32;
                if is < sk.len() && sk[is] == key { w = self.ov.slow.vals[is] as i32; is += 1; }
                let mut val = b.lval as i32;
                if il < lk.len() && lk[il] == key { val = self.ov.lval.vals[il] as i32; il += 1; }
                if iff < fk.len() && fk[iff] == key { w += self.fast.vals[iff] as i32; iff += 1; }
                let w = w.min(1000);
                if w > 0 { out.push(Edge { to: b.to, w, ty: b.ty, val, link: key }); }
                deg = k + 1;
            });
        }
        self.ov.own_links(u, |a| {
            let key = link_key(u, deg);
            deg += 1;
            let mut w = a.w as i32;
            if iff < fk.len() && fk[iff] == key { w += self.fast.vals[iff] as i32; iff += 1; }
            let w = w.min(1000);
            if w > 0 { out.push(Edge { to: a.to, w, ty: a.ty, val: a.lval as i32, link: key }); }
        });
        #[cfg(feature = "shadow")] self.ov.shadow_check(u);
    }
    fn sorted_view(&self) -> Option<crate::think2::View<'_>> {
        let base = self.base.sorted.get_or_init(|| crate::think2::SortedBase::build(&self.base));
        let mut c = self.cache.0.lock().unwrap();
        self.refresh(&mut c);
        Some(crate::think2::View { base, c })
    }
    fn stale_view(&self) -> Option<crate::think2::View<'_>> {
        let base = self.base.sorted.get()?;
        let c = self.cache.0.lock().unwrap();
        if !c.ready { return None; }
        Some(crate::think2::View { base, c })
    }
}

impl Store for Runtime {
    fn name(&self, n: u32) -> &str { let b = &self.base; if (n as usize) < b.len() { &b.names[n as usize] } else { &self.ov.new_names[n as usize - b.len()] } }
    fn set_val(&mut self, n: u32, v: i16) { if self.ov.val[n as usize] != v { self.cache.bump(); } self.ov.val[n as usize] = v; }
    fn anchor(&self, n: u32) -> Option<Anchor> { self.ov.anchors.binary_search_by_key(&n, |a| a.0).ok().map(|i| self.ov.anchors[i].1) }
    /// (The dense positions kept with `anchors`.)
    #[inline] fn anchor_xy(&self, n: u32) -> Option<(i32, i32)> { let p = self.ov.pos(n); debug_assert_eq!(p, self.anchor(n).map(|a| a.xy())); p }
    fn set_anchor(&mut self, n: u32, a: Anchor) { self.ov.set_anchor(n, a); }
    fn remove_anchor(&mut self, n: u32) { self.ov.remove_anchor(n); }
    fn set_near(&mut self, f: Option<fn(i32) -> i32>) { self.ov.set_near(f); }
    fn trim(&mut self) {
        self.ov.added.shrink(); self.ov.anchors.shrink_to_fit(); self.ov.xy.shrink_to_fit(); self.ov.val.shrink_to_fit();
        self.ov.new_tags.shrink_to_fit(); self.ov.new_keys.shrink_to_fit(); self.ov.new_names.shrink_to_fit();
        self.ov.slow.keys.shrink_to_fit(); self.ov.slow.vals.shrink_to_fit(); self.fast.keys.shrink_to_fit(); self.fast.vals.shrink_to_fit();
    }
    fn links(&self, u: u32, out: &mut Vec<Link>) {
        // (Cost only: one merge walk over each sorted override list, as `edges`, rather than a
        // binary search per link and list; a key absent from a list reads as before.)
        out.reserve(self.degree_bound(u));
        let (mut is, mut il, mut iff) = (self.ov.slow.start(u), self.ov.lval.start(u), self.fast.start(u));
        let (sk, lk, fk) = (&self.ov.slow.keys, &self.ov.lval.keys, &self.fast.keys);
        let mut deg = 0;
        if (u as usize) < self.base.len() {
            self.base.decode(u, |k, b| {
                let key = link_key(u, k);
                while is < sk.len() && sk[is] < key { is += 1; }
                while il < lk.len() && lk[il] < key { il += 1; }
                while iff < fk.len() && fk[iff] < key { iff += 1; }
                let slow = if is < sk.len() && sk[is] == key { self.ov.slow.vals[is] } else { b.w };
                let lval = if il < lk.len() && lk[il] == key { self.ov.lval.vals[il] } else { b.lval };
                let fast = if iff < fk.len() && fk[iff] == key { self.fast.vals[iff] } else { 0 };
                out.push(Link { key, to: b.to, ty: b.ty, slow, lval, fast });
                deg = k + 1;
            });
        }
        self.ov.own_links(u, |a| {
            let key = link_key(u, deg);
            deg += 1;
            while iff < fk.len() && fk[iff] < key { iff += 1; }
            let fast = if iff < fk.len() && fk[iff] == key { self.fast.vals[iff] } else { 0 };
            out.push(Link { key, to: a.to, ty: a.ty, slow: a.w, lval: a.lval, fast });
        });
        #[cfg(feature = "shadow")] self.ov.shadow_check(u);
    }
    /// The first link from `u` to `v` of type `ty`, as the trait's `find` (same order, same key),
    /// without building every link (note 07: relinking a moved place to every other place called
    /// this once a place pair, and the allocation and weight lookups were most of a think's cost
    /// in big maps).
    fn find(&self, u: u32, v: u32, ty: u8) -> Option<LinkKey> {
        let mut deg = 0;
        let mut hit: Option<LinkKey> = None;
        if (u as usize) < self.base.len() {
            self.base.decode(u, |k, b| { if hit.is_none() && b.to == v && b.ty == ty { hit = Some(link_key(u, k)); } deg = k + 1; });
        }
        if hit.is_some() { return hit; }
        // (Only targets and types: no weight is read, so none is computed.)
        let (r, a) = (self.ov.added.range(u), &self.ov.added);
        for i in r { if a.to.get(i) == v && a.ty[i] & !EXPLICIT == ty { return Some(link_key(u, deg)); } deg += 1; }
        None
    }
    fn topo_stamp(&self) -> Option<(u64, u64)> { self.cache.topo_stamp() }
    fn targets(&self, u: u32, f: &mut dyn FnMut(u32)) {
        if (u as usize) < self.base.len() { self.base.decode(u, |_, b| f(b.to)); }
        let (r, a) = (self.ov.added.range(u), &self.ov.added);
        for i in r { f(a.to.get(i)); }
    }
    fn link(&self, key: LinkKey) -> Link {
        let (u, k) = (link_src(key), link_pos(key));
        let fast = self.fast.get(key).unwrap_or(0);
        if let Some(b) = self.base.base_link(u, k) {
            return Link { key, to: b.to, ty: b.ty, slow: self.ov.slow.get(key).unwrap_or(b.w), lval: self.ov.lval.get(key).unwrap_or(b.lval), fast };
        }
        let j = self.added_index(u, k);
        let a = self.ov.own_at(u, self.ov.added.range(u).start + j);
        #[cfg(feature = "shadow")] self.ov.shadow_check(u);
        Link { key, to: a.to, ty: a.ty, slow: a.w, lval: a.lval, fast }
    }
    fn set_slow(&mut self, key: LinkKey, w: i16) {
        let (u, k) = (link_src(key), link_pos(key));
        self.cache.touch(u);
        match self.base.base_link(u, k) {
            Some(b) => self.ov.slow.set(key, if w == b.w { None } else { Some(w) }),
            None => { let j = self.added_index(u, k); let a = self.ov.own_at(u, self.ov.added.range(u).start + j); self.ov.set_own(u, j, w, a.lval); }
        }
    }
    fn set_lval(&mut self, key: LinkKey, v: i16) {
        let (u, k) = (link_src(key), link_pos(key));
        self.cache.touch(u);
        match self.base.base_link(u, k) {
            Some(b) => self.ov.lval.set(key, if v == b.lval { None } else { Some(v) }),
            None => { let j = self.added_index(u, k); let a = self.ov.own_at(u, self.ov.added.range(u).start + j); self.ov.set_own(u, j, a.w, v); }
        }
    }
    fn set_fast(&mut self, key: LinkKey, f: i16) { if self.fast.get(key).unwrap_or(0) != f { self.cache.touch(link_src(key)); } self.fast.set(key, if f == 0 { None } else { Some(f) }); }
    fn fast_entries(&self) -> Vec<(LinkKey, i16)> { self.fast.keys.iter().copied().zip(self.fast.vals.iter().copied()).collect() }
    fn map_fast(&mut self, f: &mut dyn FnMut(i16) -> i16) {
        let mut i = 0;
        while i < self.fast.keys.len() {
            let v = f(self.fast.vals[i]);
            if v != self.fast.vals[i] { self.cache.touch(link_src(self.fast.keys[i])); }
            if v == 0 { self.fast.keys.remove(i); self.fast.vals.remove(i); } else { self.fast.vals[i] = v; i += 1; }
        }
    }
    fn fast_total(&self) -> i64 { self.fast.vals.iter().map(|&f| (f as i64).abs()).sum() }
    fn add_tags(&mut self, n: u32, tags: u8) { let b = self.base.len(); assert!(n as usize >= b, "a base node's tags are the species'"); self.ov.new_tags[n as usize - b] |= tags; }
    fn add_node(&mut self, name: &str, val: i32, tags: u8, anchor: Option<Anchor>, origin: u64) -> u32 {
        let id = self.len() as u32;
        self.cache.bump(); self.cache.topo_bump();
        self.ov.val.push(val.clamp(-1000, 1000) as i16);
        self.ov.new_tags.push(tags | if anchor.is_some() { tag::ANCHORED } else { 0 });
        self.ov.new_keys.push(node_key(origin, id as u64));
        self.ov.new_names.push(name.to_string());
        if let Some(a) = anchor { self.set_anchor(id, a); }
        id
    }
    fn add_link(&mut self, u: u32, v: u32, ty: u8, w: i32, lval: i32) -> LinkKey {
        let k = self.base.degree(u) + self.ov.own_degree(u);
        assert!(k < 1 << LINK_BITS);
        self.cache.touch(u); self.cache.topo_bump();
        self.ov.push_own(Added { src: u, to: v, ty, w: w.clamp(0, 1000) as i16, lval: lval.clamp(-1000, 1000) as i16 });
        link_key(u, k)
    }
    fn bytes(&self) -> Bytes { Bytes { shared: self.base.bytes(), own: self.ov.bytes(), fast: self.fast.bytes() } }
    fn link_count(&self) -> usize { self.base.links + self.ov.added_len() }
    fn base_degree(&self, u: u32) -> usize { self.base.degree(u) }
    fn own_sources(&self) -> Vec<u32> { self.ov.own_sources() }
    fn remove_link(&mut self, key: LinkKey) {
        let (u, k) = (link_src(key), link_pos(key));
        let j = self.added_index(u, k);
        self.cache.touch(u); self.cache.topo_bump();
        self.ov.remove_own(u, j);
        let (s, e) = (self.fast.start(u), self.fast.start(u + 1));
        let mut moved = Sparse::default();
        for j in s..e {
            let (kk, v) = (self.fast.keys[j], self.fast.vals[j]);
            if link_pos(kk) == k { continue; }
            moved.keys.push(if link_pos(kk) > k { kk - 1 } else { kk }); moved.vals.push(v);
        }
        self.fast.keys.splice(s..e, moved.keys);
        self.fast.vals.splice(s..e, moved.vals);
    }
}

// ------------------------------------------------------------------------------------- expanded

/// The inspectable form: plain CSR, every value spelled out (i16 weights, dense fast weights).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Expanded {
    /// Nodes `0..nbase` came from the species base; the first `base_deg[u]` links of each node did.
    pub nbase: usize,
    pub base_deg: Vec<u32>,
    pub offsets: Vec<u32>,
    pub val: Vec<i16>,
    pub tags: Vec<u8>,
    pub keys: Vec<u32>,
    pub anchors: Vec<(u32, Anchor)>,
    pub names: Vec<String>,
    pub targets: Vec<u32>,
    pub ltype: Vec<u8>,
    pub slow: Vec<i16>,
    pub lval: Vec<i16>,
    pub fast: Vec<i16>,
}

impl Expanded {
    #[inline] pub fn range(&self, u: u32) -> std::ops::Range<usize> { self.offsets[u as usize] as usize..self.offsets[u as usize + 1] as usize }
    #[inline] fn idx(&self, key: LinkKey) -> usize {
        let r = self.range(link_src(key));
        assert!(link_pos(key) < r.len(), "link key past the end of its node's links");
        r.start + link_pos(key)
    }
    /// Compile back into the runtime form over a species base: whatever differs from the base
    /// goes into the overlay. Panics if this mind isn't built on that base.
    pub fn compile(&self, base: &Arc<Base>) -> Runtime {
        assert_eq!(self.nbase, base.len());
        let mut r = Runtime::new(base.clone());
        r.ov.val = self.val.clone();
        r.ov.anchors = self.anchors.clone();
        r.ov.sync_xy();
        for u in 0..self.len() as u32 {
            let rg = self.range(u);
            let bd = self.base_deg[u as usize] as usize;
            if (u as usize) < self.nbase {
                assert_eq!(bd, base.degree(u));
                base.decode(u, |k, b| {
                    let l = rg.start + k;
                    assert!(self.targets[l] == b.to && self.ltype[l] == b.ty, "not this base's link");
                    if self.slow[l] != b.w { r.ov.slow.set(link_key(u, k), Some(self.slow[l])); }
                    if self.lval[l] != b.lval { r.ov.lval.set(link_key(u, k), Some(self.lval[l])); }
                });
            } else {
                r.ov.new_tags.push(self.tags[u as usize]); r.ov.new_keys.push(self.keys[u as usize]); r.ov.new_names.push(self.names[u as usize].clone());
            }
            for l in rg.start + bd..rg.end { r.ov.push_own(Added { src: u, to: self.targets[l], ty: self.ltype[l], w: self.slow[l], lval: self.lval[l] }); }
            for (k, l) in rg.enumerate() { if self.fast[l] != 0 { r.fast.set(link_key(u, k), Some(self.fast[l])); } }
        }
        r
    }
    /// Bytes counted as the thought graph counted its graph form (no allocator slack or names).
    pub fn graph_bytes(&self) -> usize {
        self.val.len() * 2 + self.tags.len() + self.keys.len() * 4 + self.anchors.len() * std::mem::size_of::<(u32, Anchor)>()
            + self.offsets.len() * 4 + self.targets.len() * 4 + self.slow.len() * 2 + self.lval.len() * 2 + self.ltype.len()
    }
}

impl Form for Expanded {
    fn len(&self) -> usize { self.val.len() }
    #[inline] fn val(&self, n: u32) -> i32 { self.val[n as usize] as i32 }
    #[inline] fn tags(&self, n: u32) -> u8 { self.tags[n as usize] }
    #[inline] fn key(&self, n: u32) -> u32 { self.keys[n as usize] }
    #[inline]
    fn edges(&self, u: u32, out: &mut Vec<Edge>) {
        let r = self.range(u);
        for (k, l) in r.enumerate() {
            let w = (self.slow[l] as i32 + self.fast[l] as i32).min(1000);
            if w > 0 { out.push(Edge { to: self.targets[l], w, ty: self.ltype[l], val: self.lval[l] as i32, link: link_key(u, k) }); }
        }
    }
}

impl Store for Expanded {
    fn name(&self, n: u32) -> &str { &self.names[n as usize] }
    fn set_val(&mut self, n: u32, v: i16) { self.val[n as usize] = v; }
    fn anchor(&self, n: u32) -> Option<Anchor> { self.anchors.binary_search_by_key(&n, |a| a.0).ok().map(|i| self.anchors[i].1) }
    fn set_anchor(&mut self, n: u32, a: Anchor) {
        match self.anchors.binary_search_by_key(&n, |a| a.0) { Ok(i) => self.anchors[i].1 = a, Err(i) => self.anchors.insert(i, (n, a)) }
    }
    fn remove_anchor(&mut self, n: u32) { if let Ok(i) = self.anchors.binary_search_by_key(&n, |a| a.0) { self.anchors.remove(i); } }
    fn links(&self, u: u32, out: &mut Vec<Link>) {
        for (k, l) in self.range(u).enumerate() {
            out.push(Link { key: link_key(u, k), to: self.targets[l], ty: self.ltype[l], slow: self.slow[l], lval: self.lval[l], fast: self.fast[l] });
        }
    }
    fn link(&self, key: LinkKey) -> Link {
        let l = self.idx(key);
        Link { key, to: self.targets[l], ty: self.ltype[l], slow: self.slow[l], lval: self.lval[l], fast: self.fast[l] }
    }
    fn set_slow(&mut self, key: LinkKey, w: i16) { let l = self.idx(key); self.slow[l] = w; }
    fn set_lval(&mut self, key: LinkKey, v: i16) { let l = self.idx(key); self.lval[l] = v; }
    fn set_fast(&mut self, key: LinkKey, f: i16) { let l = self.idx(key); self.fast[l] = f; }
    fn fast_entries(&self) -> Vec<(LinkKey, i16)> {
        let mut v = vec![];
        for u in 0..self.len() as u32 { for (k, l) in self.range(u).enumerate() { if self.fast[l] != 0 { v.push((link_key(u, k), self.fast[l])); } } }
        v
    }
    fn map_fast(&mut self, f: &mut dyn FnMut(i16) -> i16) { for x in self.fast.iter_mut().filter(|x| **x != 0) { *x = f(*x); } }
    fn fast_total(&self) -> i64 { self.fast.iter().map(|&f| (f as i64).abs()).sum() }
    fn add_tags(&mut self, n: u32, tags: u8) { self.tags[n as usize] |= tags; }
    fn add_node(&mut self, name: &str, val: i32, tags: u8, anchor: Option<Anchor>, origin: u64) -> u32 {
        let id = self.len() as u32;
        self.val.push(val.clamp(-1000, 1000) as i16);
        self.tags.push(tags | if anchor.is_some() { tag::ANCHORED } else { 0 });
        self.keys.push(node_key(origin, id as u64));
        self.names.push(name.to_string());
        self.base_deg.push(0);
        let end = *self.offsets.last().unwrap();
        self.offsets.push(end);
        if let Some(a) = anchor { self.set_anchor(id, a); }
        id
    }
    fn add_link(&mut self, u: u32, v: u32, ty: u8, w: i32, lval: i32) -> LinkKey {
        let at = self.offsets[u as usize + 1] as usize;
        let k = at - self.offsets[u as usize] as usize;
        self.targets.insert(at, v); self.ltype.insert(at, ty); self.slow.insert(at, w.clamp(0, 1000) as i16);
        self.lval.insert(at, lval.clamp(-1000, 1000) as i16); self.fast.insert(at, 0);
        for o in &mut self.offsets[u as usize + 1..] { *o += 1; }
        link_key(u, k)
    }
    fn bytes(&self) -> Bytes { Bytes { shared: 0, own: self.graph_bytes(), fast: self.fast.len() * 2 } }
    fn link_count(&self) -> usize { self.targets.len() }
    fn base_degree(&self, u: u32) -> usize { self.base_deg[u as usize] as usize }
    fn remove_link(&mut self, key: LinkKey) {
        let u = link_src(key);
        assert!(link_pos(key) >= self.base_deg[u as usize] as usize, "not one of the mind's own links");
        let l = self.idx(key);
        self.targets.remove(l); self.ltype.remove(l); self.slow.remove(l); self.lval.remove(l); self.fast.remove(l);
        for o in &mut self.offsets[u as usize + 1..] { *o -= 1; }
    }
}
