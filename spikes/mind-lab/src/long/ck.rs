//! One description per type of how its state goes to and from a checkpoint: `Ck::ck` both writes
//! (saving) and reads back into place (loading), so the two can never disagree.
//!
//! Everything is integers: each value is a zig-zag varint, a length comes before every list, and
//! strings and habit descriptions are bytes. Habit descriptions shared between minds are written
//! once per file and referred to by index after that.
//!
//! Two kinds of type:
//! - **fresh** (`fresh!`): every field is written, so a blank one can be made and filled. Lists
//!   that grow during a run (habits, episodes, notes) hold these.
//! - **in place** (`inplace!`): some fields are fixed at build time and shared or not plain data
//!   (the species base, kind tables, function pointers, configuration). The loader builds the
//!   valley from its run spec first and then reads every changing field into place. Each
//!   `inplace!` lists every field, either written or `skip`ped, so the compiler refuses a field
//!   added later and forgotten here.

use crate::habits::lang::Desc;
use crate::habits::run::Habit;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, OnceLock};

/// A checkpoint body being written or read.
pub struct Cx {
    pub reading: bool,
    pub buf: Vec<u8>,
    pub pos: usize,
    /// Reading: where the body ends in `buf` (a reader may hold the whole file).
    end: usize,
    err: Option<String>,
    descs: Vec<Arc<Desc>>,
    desc_ix: HashMap<u64, Vec<usize>>,
    /// Writing as a stream: written bytes are handed on (and `buf` emptied) every `SPILL` bytes,
    /// so a save never holds the whole file. `spilled` counts what was handed on.
    spill: Option<Box<dyn FnMut(&[u8])>>,
    pub spilled: u64,
    /// The body's form (`FORM_DENSE` or `FORM`): how expectation rows and the study counters
    /// are written, or were written in the file being read. A file format's loader sets it from
    /// the file's version.
    pub form: u32,
    /// `mind::Config::sleep_debt` of the mind being written or read: its senses carry
    /// `Body::debt` (set by `Mind`'s own description around its fields).
    pub debt: bool,
    /// The version of the file format being written or read, where its loader says
    /// (`Cx::of_version`); `u32::MAX` (the newest) otherwise.
    pub ver: u32,
    /// Reading: the tick of the minds' clock the file was saved at, where its loader knows it before
    /// the minds (`u32::MAX` otherwise).
    /// Nothing in a mind may be from after it.
    pub now: u32,
}

/// The first body form: every expectation row dense (all its cells, zeros too), and the habit
/// studies' counters inside each mind's chains. `Cx::writer` and `Cx::reader` keep it, so the
/// buffers other formats build with them (the wildlife spike's saves, the village checkpoints
/// of `long::checkpoint`) are unchanged.
pub const FORM_DENSE: u32 = 1;
/// The second form (stand-in world checkpoints from `wild::save` version 3): an expectation row
/// is its width, then only its non-zero cells, and the study counters follow the chains only
/// for a mind whose run keeps them (a flag, then the counters).
pub const FORM: u32 = 2;

/// Bytes a streaming writer holds before handing them on.
pub const SPILL: usize = 1 << 16;

impl Cx {
    pub fn writer() -> Cx { Cx { reading: false, buf: Vec::new(), pos: 0, end: 0, err: None, descs: vec![], desc_ix: HashMap::new(), spill: None, spilled: 0, form: FORM_DENSE, debt: false, ver: u32::MAX, now: u32::MAX } }
    /// A writer that hands its bytes to `f` as it goes (`finish` hands on the rest).
    pub fn streaming(f: Box<dyn FnMut(&[u8])>) -> Cx { Cx { spill: Some(f), ..Cx::writer() } }
    pub fn reader(buf: Vec<u8>) -> Cx { let end = buf.len(); Cx { reading: true, buf, pos: 0, end, err: None, descs: vec![], desc_ix: HashMap::new(), spill: None, spilled: 0, form: FORM_DENSE, debt: false, ver: u32::MAX, now: u32::MAX } }
    /// This writer or reader, in body form `form`.
    pub fn in_form(mut self, form: u32) -> Cx { self.form = form; self }
    /// The file format's version (`Cx::ver`).
    pub fn of_version(mut self, ver: u32) -> Cx { self.ver = ver; self }
    /// A reader over `buf[from..to]` (the body of a whole file, without copying it out).
    pub fn reader_in(buf: Vec<u8>, from: usize, to: usize) -> Cx { let mut c = Cx::reader(buf); c.pos = from; c.end = to; c }
    pub fn fail(&mut self, why: &str) { if self.err.is_none() { self.err = Some(format!("{why} (at byte {})", self.pos)); } }
    /// Refuse what was read if `check` (`long::sound`) finds it doesn't hold. Asked only of a file
    /// that has read well so far.
    pub(crate) fn sound(&mut self, check: impl FnOnce() -> Result<(), &'static str>) { if !self.bad() { if let Err(why) = check() { self.fail(why); } } }
    pub fn bad(&self) -> bool { self.err.is_some() }
    pub fn error(&self) -> Option<&str> { self.err.as_deref() }
    pub fn at_end(&self) -> bool { self.pos == self.end }
    /// Bytes written so far (handed on and held).
    pub fn written(&self) -> u64 { self.spilled + self.buf.len() as u64 }
    #[inline] fn spill_if_full(&mut self) {
        if self.buf.len() >= SPILL { if let Some(f) = self.spill.as_mut() { f(&self.buf); self.spilled += self.buf.len() as u64; self.buf.clear(); } }
    }
    /// A streaming writer: hand on what is still held.
    pub fn finish(&mut self) { if let Some(f) = self.spill.as_mut() { if !self.buf.is_empty() { f(&self.buf); } self.spilled += self.buf.len() as u64; self.buf.clear(); } }

    /// One integer: written (and returned) when saving; read (and returned) when loading.
    pub fn v(&mut self, x: i64) -> i64 {
        if !self.reading {
            let mut z = ((x << 1) ^ (x >> 63)) as u64;
            loop { let b = (z & 127) as u8; z >>= 7; if z == 0 { self.buf.push(b); break; } self.buf.push(b | 128); }
            self.spill_if_full();
            return x;
        }
        if self.bad() { return 0; }
        let (mut z, mut shift) = (0u64, 0u32);
        loop {
            let Some(&b) = self.buf[..self.end].get(self.pos) else { self.fail("the file ends early"); return 0 };
            self.pos += 1;
            if shift >= 64 { self.fail("a number too long"); return 0; }
            z |= ((b & 127) as u64) << shift;
            shift += 7;
            if b < 128 { break; }
        }
        (z >> 1) as i64 ^ -((z & 1) as i64)
    }
    /// A length (a count of things that follow, each at least a byte).
    pub fn len(&mut self, n: usize) -> usize {
        let v = self.v(n as i64);
        if !self.reading { return n; }
        if v < 0 || v as u64 > (self.end - self.pos) as u64 { self.fail("a length past the end"); return 0; }
        v as usize
    }
    pub fn bytes(&mut self, b: &mut Vec<u8>) {
        let n = self.len(b.len());
        if !self.reading { self.buf.extend_from_slice(b); self.spill_if_full(); return; }
        if self.bad() { return; }
        b.clear(); b.extend_from_slice(&self.buf[self.pos..self.pos + n]); self.pos += n;
    }
    /// A habit description: written whole the first time, then by its index.
    fn desc(&mut self, d: &mut Arc<Desc>) {
        if !self.reading {
            let dg = d.digest();
            let found = self.desc_ix.get(&dg).and_then(|v| v.iter().copied().find(|&k| *self.descs[k] == **d));
            if let Some(k) = found { self.v(k as i64 + 1); return; }
            self.v(0);
            let mut b = d.encode(); self.bytes(&mut b);
            self.desc_ix.entry(dg).or_default().push(self.descs.len());
            self.descs.push(d.clone());
            return;
        }
        let k = self.v(0);
        if self.bad() { return; }
        if k > 0 {
            match self.descs.get(k as usize - 1) { Some(x) => *d = x.clone(), None => self.fail("a habit description out of range") }
            return;
        }
        let mut b = vec![]; self.bytes(&mut b);
        if self.bad() { return; }
        match Desc::decode(&b) { Ok(x) => { let x = Arc::new(x); self.descs.push(x.clone()); *d = x; } Err(_) => self.fail("a habit description that does not decode") }
    }
}

pub trait Ck {
    fn ck(&mut self, c: &mut Cx);
    /// A blank value to read into (`None`: this type is only ever read into place).
    fn blank() -> Option<Self> where Self: Sized;
}

macro_rules! prim { ($($t:ty),*) => { $(
    impl Ck for $t {
        fn ck(&mut self, c: &mut Cx) { let v = c.v(*self as i64); if c.reading { *self = <$t>::try_from(v).unwrap_or_else(|_| { c.fail("a number out of range"); 0 }); } }
        fn blank() -> Option<Self> { Some(0) }
    }
)* } }
prim!(i8, i16, i32, i64, u8, u16, u32);
impl Ck for u64 {
    fn ck(&mut self, c: &mut Cx) { let v = c.v(*self as i64); if c.reading { *self = v as u64; } }
    fn blank() -> Option<Self> { Some(0) }
}
impl Ck for usize {
    fn ck(&mut self, c: &mut Cx) { let v = c.v(*self as u64 as i64); if c.reading { *self = usize::try_from(v as u64).unwrap_or_else(|_| { c.fail("a number out of range"); 0 }); } }
    fn blank() -> Option<Self> { Some(0) }
}
impl Ck for bool {
    fn ck(&mut self, c: &mut Cx) { let v = c.v(*self as i64); if c.reading { *self = match v { 0 => false, 1 => true, _ => { c.fail("a flag not 0 or 1"); false } }; } }
    fn blank() -> Option<Self> { Some(false) }
}
impl Ck for String {
    fn ck(&mut self, c: &mut Cx) {
        let mut b = std::mem::take(self).into_bytes(); c.bytes(&mut b);
        *self = String::from_utf8(b).unwrap_or_else(|_| { c.fail("text that is not UTF-8"); String::new() });
    }
    fn blank() -> Option<Self> { Some(String::new()) }
}
impl<T: Ck> Ck for Vec<T> {
    fn ck(&mut self, c: &mut Cx) {
        let n = c.len(self.len());
        if c.reading {
            if c.bad() { return; }
            self.truncate(n);
            for x in self.iter_mut() { x.ck(c); if c.bad() { return; } }
            // (Each is made as it is read, so a count alone asks for no memory.)
            while self.len() < n {
                let Some(mut x) = T::blank() else { c.fail("a list of fixed things has the wrong length"); return };
                x.ck(c);
                if c.bad() { return; }
                self.push(x);
            }
            return;
        }
        for x in self.iter_mut() { x.ck(c); if c.bad() { return; } }
    }
    fn blank() -> Option<Self> { Some(vec![]) }
}
impl<T: Ck> Ck for Option<T> {
    fn ck(&mut self, c: &mut Cx) {
        let some = c.v(self.is_some() as i64);
        if c.reading {
            match some {
                0 => { *self = None; return; }
                1 => if self.is_none() { match T::blank() { Some(x) => *self = Some(x), None => { c.fail("a fixed part missing from the build"); return; } } },
                _ => { c.fail("an option tag not 0 or 1"); return; }
            }
        }
        if let Some(x) = self { x.ck(c); }
    }
    fn blank() -> Option<Self> { Some(None) }
}
impl<T: Ck> Ck for Box<T> {
    fn ck(&mut self, c: &mut Cx) { (**self).ck(c) }
    fn blank() -> Option<Self> { T::blank().map(Box::new) }
}
impl<T: Ck, const N: usize> Ck for [T; N] {
    fn ck(&mut self, c: &mut Cx) { for x in self.iter_mut() { x.ck(c); } }
    fn blank() -> Option<Self> { let mut v = Vec::with_capacity(N); for _ in 0..N { v.push(T::blank()?); } v.try_into().ok() }
}
impl<K: Ck + Ord, V: Ck> Ck for BTreeMap<K, V> {
    fn ck(&mut self, c: &mut Cx) {
        if !c.reading {
            c.len(self.len());
            // (Keys can't be borrowed mutably in place; write copies of them through the same code.)
            let mut pairs: Vec<(K, V)> = std::mem::take(self).into_iter().collect();
            for (k, v) in pairs.iter_mut() { k.ck(c); v.ck(c); }
            *self = pairs.into_iter().collect();
            return;
        }
        let n = c.len(0);
        self.clear();
        for _ in 0..n {
            let (Some(mut k), Some(mut v)) = (K::blank(), V::blank()) else { c.fail("a map of fixed things"); return };
            k.ck(c); v.ck(c);
            if c.bad() { return; }
            self.insert(k, v);
        }
    }
    fn blank() -> Option<Self> { Some(BTreeMap::new()) }
}
macro_rules! tuple { ($($n:ident $i:tt),*) => {
    impl<$($n: Ck),*> Ck for ($($n,)*) {
        fn ck(&mut self, c: &mut Cx) { $( self.$i.ck(c); )* }
        fn blank() -> Option<Self> { Some(($($n::blank()?,)*)) }
    }
} }
tuple!(A 0, B 1);
tuple!(A 0, B 1, C 2);
tuple!(A 0, B 1, C 2, D 3);
tuple!(A 0, B 1, C 2, D 3, E 4);
tuple!(A 0, B 1, C 2, D 3, E 4, F 5);
tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6);
tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);

/// A type whose every field is written (and so can be made blank and filled).
macro_rules! fresh { ($($t:ident)::+ { $($f:ident),* $(,)? }) => {
    impl $crate::long::ck::Ck for $($t)::+ {
        fn ck(&mut self, c: &mut $crate::long::ck::Cx) { let $($t)::+ { $($f),* } = self; $( $f.ck(c); )* }
        fn blank() -> Option<Self> { Some($($t)::+ { $($f: $crate::long::ck::Ck::blank()?),* }) }
    }
} }
/// A type read into place: every field is listed, either written or skipped (kept as built).
/// `around |me, c| { before } { after }` runs code before and after the fields (a setting known
/// from the build that decides what follows).
macro_rules! inplace {
    ($($t:ident)::+ { $($f:ident),* $(,)? } skip { $($s:ident),* $(,)? }) => {
        $crate::long::ck::inplace!($($t)::+ { $($f),* } skip { $($s),* } around |_me, _c| {} {});
    };
    ($($t:ident)::+ { $($f:ident),* $(,)? } skip { $($s:ident),* $(,)? } around |$me:ident, $c:ident| $before:block $after:block) => {
        impl $crate::long::ck::Ck for $($t)::+ {
            fn ck(&mut self, c: &mut $crate::long::ck::Cx) {
                { let $me = &mut *self; let $c = &mut *c; $before }
                { let $($t)::+ { $($f,)* $($s: _,)* } = &mut *self; $( $f.ck(c); )* }
                { let $me = self; let $c = c; $after }
            }
            fn blank() -> Option<Self> { None }
        }
    };
}
/// An enum of unit variants, by its variants in order.
macro_rules! units { ($t:path [$($v:ident),* $(,)?]) => {
    impl $crate::long::ck::Ck for $t {
        fn ck(&mut self, c: &mut $crate::long::ck::Cx) {
            let all = [$(<$t>::$v),*];
            let k = c.v(all.iter().position(|x| x == self).unwrap_or(0) as i64);
            if c.reading { match usize::try_from(k).ok().and_then(|k| all.get(k)) { Some(x) => *self = *x, None => c.fail("an unknown variant") } }
        }
        fn blank() -> Option<Self> { [$(<$t>::$v),*].first().copied() }
    }
} }

// ------------------------------------------------------------------ habits

/// A placeholder description for a blank habit (the real one is read straight after).
fn blank_desc() -> Arc<Desc> {
    static D: OnceLock<Arc<Desc>> = OnceLock::new();
    D.get_or_init(|| Arc::new(crate::habits::lang::parse(r#"(habit "blank" (when all hunger) (slot a (key place) last tick 4) (ask (top a (place) 1)))"#).expect("the blank habit parses"))).clone()
}
impl Ck for Habit {
    fn ck(&mut self, c: &mut Cx) {
        c.desc(&mut self.desc);
        self.slots.ck(c);
        let u = &mut self.uses;
        u.observes.ck(c); u.asks.ck(c); u.observe_fuel.ck(c); u.ask_fuel.ck(c); u.spent.ck(c);
        if c.reading { c.sound(|| super::sound::habit(self)); }
    }
    fn blank() -> Option<Self> { Some(Habit::new(blank_desc())) }
}
impl Ck for crate::habits::run::St {
    fn ck(&mut self, c: &mut Cx) {
        use crate::habits::run::{Ring, St, Table};
        let k = c.v(matches!(self, St::R(_)) as i64);
        if c.reading {
            match (k, &*self) { (0, St::T(_)) | (1, St::R(_)) => {}, (0, _) => *self = St::T(Table::default()), (1, _) => *self = St::R(Ring::default()), _ => { c.fail("an unknown habit slot"); return; } }
        }
        match self { St::T(t) => { t.keys.ck(c); t.cells.ck(c); } St::R(r) => { r.recs.ck(c); r.head.ck(c); } }
    }
    fn blank() -> Option<Self> { Some(crate::habits::run::St::T(Default::default())) }
}
fresh!(crate::habits::cost::Bound { ask, observe, forget });
fresh!(crate::habits::cost::Ceilings { fast, slow, idle });
fresh!(crate::habits::maker::Made { score, acc, bytes, fuel_per_ask, asked, tried, of, want, from, given, who, from_lib, map });
fresh!(crate::habits::belt::HabitConfig { on, day_len, tell_fuel, sleep_fuel, ceilings, gain, quiet });
fresh!(crate::habits::belt::Bind { pattern, habits, query, last, fired });
fresh!(crate::habits::belt::BeltStats { tells, tell_fuel, asks, ask_fuel, fired, spent, sleep_fuel, refused, fell_back });
fresh!(crate::habits::belt::Belt { cfg, habits, bounds, binds, maker, questions, made, stats, clock });

// ------------------------------------------------------------------ the mind

impl Ck for crate::graph::Anchor {
    fn ck(&mut self, c: &mut Cx) {
        use crate::graph::Anchor;
        let k = c.v(matches!(self, Anchor::Entity { .. }) as i64);
        if c.reading { match (k, &*self) { (0, Anchor::Place { .. }) | (1, Anchor::Entity { .. }) => {}, (0, _) => *self = Anchor::Place { x: 0, y: 0 }, (1, _) => *self = Anchor::Entity { id: 0, x: 0, y: 0 }, _ => { c.fail("an unknown anchor"); return; } } }
        match self { Anchor::Place { x, y } => { x.ck(c); y.ck(c); } Anchor::Entity { id, x, y } => { id.ck(c); x.ck(c); y.ck(c); } }
    }
    fn blank() -> Option<Self> { Some(crate::graph::Anchor::Place { x: 0, y: 0 }) }
}
impl Ck for crate::mind::Action {
    fn ck(&mut self, c: &mut Cx) {
        use crate::mind::Action as A;
        let k = c.v(match self { A::Stay => 0, A::WalkTo { .. } => 1, A::Flee { .. } => 2, A::Snap { .. } => 3, A::Eat { .. } => 4, A::Sleep => 5, A::Hold { .. } => 6, A::Freeze => 7, A::Call => 8, A::Charge { .. } => 9, A::GetUp => 10, A::Gather { .. } => 11, A::PutDown { .. } => 12, A::Light { .. } => 13, A::Tend { .. } => 14 });
        if c.reading {
            *self = match k { 0 => A::Stay, 1 => A::WalkTo { x: 0, y: 0 }, 2 => A::Flee { from_x: 0, from_y: 0, speed: 0 }, 3 => A::Snap { entity: 0 }, 4 => A::Eat { entity: 0 }, 5 => A::Sleep, 6 => A::Hold { entity: 0 }, 7 => A::Freeze, 8 => A::Call, 9 => A::Charge { entity: 0, x: 0, y: 0 }, 10 => A::GetUp, 11 => A::Gather { entity: 0 }, 12 => A::PutDown { entity: 0 }, 13 => A::Light { entity: 0 }, 14 => A::Tend { entity: 0 }, _ => { c.fail("an unknown action"); return; } };
        }
        match self {
            A::WalkTo { x, y } => { x.ck(c); y.ck(c); }
            A::Flee { from_x, from_y, speed } => { from_x.ck(c); from_y.ck(c); speed.ck(c); }
            A::Snap { entity } | A::Eat { entity } | A::Hold { entity } | A::Gather { entity } | A::PutDown { entity } | A::Light { entity } | A::Tend { entity } => entity.ck(c),
            A::Charge { entity, x, y } => { entity.ck(c); x.ck(c); y.ck(c); }
            _ => {}
        }
    }
    fn blank() -> Option<Self> { Some(crate::mind::Action::Stay) }
}
fresh!(crate::store::Sparse { keys, vals });
fresh!(crate::store::Added { src, to, ty, w, lval });
/// A mind's own part of its store. The same stream as when the added links were a flat list (so
/// files are unchanged): each added link's values. Read back, each part is checked against those
/// before it (`sound`) before anything is sized or looked up by it, and the links are classified
/// by the anchors read before them.
fn overlay_ck(o: &mut crate::store::Overlay, base: &crate::store::Base, c: &mut Cx) {
    use super::sound;
    o.val.ck(c); o.anchors.ck(c);
    if c.reading { c.sound(|| sound::anchors(o, base)); if c.bad() { return; } o.sync_xy(); }
    o.slow.ck(c); o.lval.ck(c); o.new_tags.ck(c); o.new_keys.ck(c); o.new_names.ck(c);
    if !c.reading {
        c.len(o.added_len());
        for u in o.own_sources() { o.own_links(u, |mut a| a.ck(c)); }
        return;
    }
    c.sound(|| sound::nodes(o, base));
    let mut list: Vec<crate::store::Added> = vec![];
    list.ck(c);
    c.sound(|| sound::added(&list, o.val.len(), base));
    if !c.bad() { o.set_added(&list); }
}
impl Ck for crate::store::Runtime {
    fn ck(&mut self, c: &mut Cx) {
        let crate::store::Runtime { base, ov, fast, cache } = self;
        overlay_ck(ov, base, c);
        if c.bad() { return; }
        fast.ck(c);
        // The compiled links are a cache of the overlay: start it afresh (it rebuilds on the next think).
        if c.reading { *cache = crate::think2::Compiled::new(); c.sound(|| super::sound::fast(self)); }
    }
    fn blank() -> Option<Self> { None }
}
fresh!(crate::think::Parked { act });
fresh!(crate::think::Mods { hunger, arousal, mood, fatigue, stress, focus, intent, hunger2, courage, ally });
fresh!(crate::think::Params { hops, frontier, hop_decay, persist, carry_spread, min_act, max_act, ws_k, active_cap, budget, exact, index_ties, settle, settle_margin, skip_margin });
fresh!(crate::think::Hop { frontier, flows });
// (`desperate` is a setting a run's spec gives, rebuilt before a load reads into place; it isn't
// in the file, so the file format and its pinned hashes stand.)
inplace!(crate::mind::Config { sleep_keep, overlay_steps_of_4, stochastic_learning, own_fade, comfort_gate, walk_cost, hold_goal, focus, flee_from_all, prune_places, expect_at_edge, food_contingent, felt_without_sources, habituate, needs_in_choice, courage_spread, novelty_keep, dormancy, protect_social, think_v2, integrate_window, sight_options } skip { desperate, desperate_rest, empty_memory, judge_by_sight, dark_no_evidence, exhausted_sleeps, lethal_wakes, absence_by_sight, search_near, search_wanted, harm1, harm2, place_cap, place_cap_hard, keep_seen, map_hold, walk_once, approach_own, own_cell, sleep_pace, rest_here, where_k, relief_objs, sleep_debt, stand_choice, forage, night_fade, empty_fade, harm_walk, food_by_edible, sight_empty, seen_water, seen_food, starving_no_fade, place_felt, want_here, felt_things, new_ground, thin_food, quarter, fright, memo, goal_context, rest_at_place, clock_sleep, rest_spot, no_gain });
fresh!(crate::mind::NoGain { id, best, need, since, last, doubt });
fresh!(crate::mind::Geometry { sight, place_radius, grid_w, grid_h });
fresh!(crate::mind::Temperament { reactivity, aggression });
fresh!(crate::mind::Held { intent, lapse, dropped, boost, alarm, response, pin_stress, last_scores, calling });
fresh!(crate::mind::Expect { intent, node, x, y, tol, pace, hidden, from, until, w });
fresh!(crate::mind::PlanState { expects, broken, breaches });
fresh!(crate::mind::Offer { node, x, y });
fresh!(crate::mind::ProcState { offers, running, wake, no_context });
// (`Body::debt` is in the file only for a mind with `Config::sleep_debt`, a setting known from the
// build before its state is read (`Cx::debt`, set by `Mind`'s description): the senses it buffers
// between thinks carry it. Every other file is as before, its version and pinned hashes too.)
impl Ck for crate::mind::Body {
    fn ck(&mut self, c: &mut Cx) { let crate::mind::Body { x, y, hunger, pain, asleep, drowsy, hunger2, rh, debt, lying } = self; x.ck(c); y.ck(c); hunger.ck(c); pain.ck(c);
        // (`lying` rides as `asleep`'s second bit, so files without it are byte for byte as before.)
        let v = c.v(*asleep as i64 | (*lying as i64) << 1); if c.reading { if !(0..=3).contains(&v) { c.fail("a flag not 0 to 3"); } *asleep = v & 1 != 0; *lying = v & 2 != 0; }
        drowsy.ck(c); hunger2.ck(c); rh.ck(c); if c.debt { debt.ck(c); } }
    fn blank() -> Option<Self> { Some(crate::mind::Body { x: Ck::blank()?, y: Ck::blank()?, hunger: Ck::blank()?, pain: Ck::blank()?, asleep: Ck::blank()?, drowsy: Ck::blank()?, hunger2: Ck::blank()?, rh: Ck::blank()?, debt: 0, lying: false }) }
}
fresh!(crate::mind::Seen { id, kind, x, y, approaching, available });
// (`Sense::worth` isn't in the file: it is a tick's sense of food, never kept in a buffered sense,
// so the file format and its pinned hashes stand.)
impl Ck for crate::mind::Sense {
    fn ck(&mut self, c: &mut Cx) { let crate::mind::Sense { tick, seed, body, seen, cues, alarms, smell, worth: _ } = self; tick.ck(c); seed.ck(c); body.ck(c); seen.ck(c); cues.ck(c); alarms.ck(c); smell.ck(c); }
    fn blank() -> Option<Self> { Some(crate::mind::Sense { tick: Ck::blank()?, seed: Ck::blank()?, body: Ck::blank()?, seen: Ck::blank()?, cues: Ck::blank()?, alarms: Ck::blank()?, smell: Ck::blank()?, worth: None }) }
}
fresh!(crate::mind::Episode { tick, place, ws, valence, arousal });
fresh!(crate::mind::Consol { last_units, total_units, idle_ticks, replays, moved, lost, forced });
fresh!(crate::mind::Puzzle { place, kind, strength, since });
fresh!(crate::mind::Percept { entity, kind, x, y, place, approaching, node, expected, error, moved });
impl Ck for crate::mind::Row {
    // `FORM_DENSE`: as the dense `Vec<i16>` it was: its length, then every value (zeros too).
    // `FORM`: its width, the count of non-zero cells, then each one's key (as the gap from the
    // previous key) and value.
    fn ck(&mut self, c: &mut Cx) {
        if c.form >= FORM {
            if !c.reading {
                c.v(self.len() as i64); c.v(self.held() as i64);
                let mut last = -1i64;
                for k in 0..self.len() { let x = self[k]; if x != 0 { c.v(k as i64 - last - 1); c.v(x as i64); last = k as i64; } }
                return;
            }
            let w = c.v(0);
            let n = c.len(0);
            if c.bad() { return; }
            if !(0..=u16::MAX as i64).contains(&w) { c.fail("an expectation row too wide"); return; }
            if n as i64 > w { c.fail("an expectation row with more cells than its width"); return; }
            *self = crate::mind::Row::zeros(w as usize);
            let mut last = -1i64;
            for _ in 0..n {
                let gap = c.v(0); let mut x = 0i16; x.ck(c);
                if c.bad() { return; }
                // (The gap first: a huge one would wrap round.)
                if gap < 0 || gap >= w || last + 1 + gap >= w { c.fail("an expectation cell out of order or past the row"); return; }
                let k = last + 1 + gap;
                if x == 0 { c.fail("a zero expectation cell in a sparse row"); return; }
                self.set(k as usize, x); last = k;
            }
            return;
        }
        let n = c.len(self.len());
        if !c.reading { for k in 0..n { c.v(self[k] as i64); } return; }
        if c.bad() { return; }
        if n > u16::MAX as usize { c.fail("an expectation row too wide"); return; }
        *self = crate::mind::Row::zeros(n);
        for k in 0..n { let mut x = 0i16; x.ck(c); if c.bad() { return; } self.set(k, x); }
    }
    fn blank() -> Option<Self> { Some(crate::mind::Row::default()) }
}
impl Ck for crate::mind::Dormant {
    // As the plain record it was: node, anchor, valence, place, expectations, entity, links, night.
    fn ck(&mut self, c: &mut Cx) {
        let mut x = self.thaw();
        let (mut node, mut anchor, mut place, mut since) = (self.node, self.anchor, self.place, self.since);
        node.ck(c); anchor.ck(c); x.val.ck(c); place.ck(c); x.expect.ck(c); x.entity.ck(c); x.out.ck(c); x.inl.ck(c); since.ck(c);
        if c.reading && !c.bad() { *self = crate::mind::Dormant::new(node, anchor, place, since, &x); }
    }
    fn blank() -> Option<Self> { Some(crate::mind::Dormant::new(0, None, None, 0, &crate::mind::Cold::default())) }
}
fresh!(crate::mind::Report { ws, hops, percepts, inject, scores, action, why, gate, glance_on, glance_ratio, skipped, lead_at, hops_run, frontier_cap, visits, absent, learnt, backlog, consolidated, searching, in_sight, option, contest });
fresh!(crate::small::SmallStats { trained, asked, acted, empty, unreachable, agree, disagree, no_answer, carry_agree, carry_disagree, fuel });
fresh!(crate::small::Small { table, bound, ceilings, stride, shadow, key, last_code, stats });
inplace!(crate::mind::Mind {
    store, who, st, mods, params, cfg, geo, unlearnt, spare_places, place_nodes, entity_nodes, entity_kinds, expect, episodes, goal, flee_left, flee_from,
    prev_pain, trace, last, learn, pin_arousal, pin_mood, skip_sleep, temperament, idle_consolidation, consol, puzzle, search_wp, search_n, napping,
    volatility, feelings, young_from, nights, held, charges, plan, food2, familiar, spent, place_seen, pruned, every, phase, last_think, buffered,
    cont, dt, day_novelty, social, rel_to, cold, dormancy, named, stored_nodes, glance_body, depth_cut, small, full_when_engaged, procs, charged,
} skip { roles, kinds, near_weight, found_empty, seeing, here_cells, life_h, fast, ep_memo, nap_last, eat_nogain, nogain_last, at, in_look, forage_rate, forage_fed, forage_pick, night_at, night_part, empty_at, fade_h, season, fade_now, fade_kind, walk_for, empty_w, here_things, tonight, walk_thing, ground, ground_pick, legs, fear, memo, memo_priors, no_gain }
// (`Config::sleep_debt`, set from the build: the debt in the buffered senses, then the count of
// eating that gained nothing (`eat_nogain`, `nogain_last`), after every other field, so the files
// of minds without it are unchanged. `Cx::debt` is put back for whatever holds the mind.
// `Config::night_fade`, also set from the build: the time of the last night and the part of a
// night counted since the last whole one (`night_at`, `night_part`), last, likewise.)
around |m, c| { c.debt = m.cfg.sleep_debt; } { if m.cfg.sleep_debt { m.eat_nogain.ck(c); m.nogain_last.ck(c); } if m.cfg.night_fade.is_some() { m.night_at.ck(c); m.night_part.ck(c); } if m.cfg.no_gain { m.no_gain.ck(c); } c.debt = false; if c.reading { let now = c.now; c.sound(|| super::sound::mind(m, now)); } });
/// `Config::forage`'s learnt state (`Mind::forage_rate`, `Mind::forage_fed`), which `Ck for Mind`
/// skips: a layer that turns `forage` on writes it after the mind, so files of every mode
/// without it are unchanged. (`forage_pick` is set afresh at every think.)
pub fn forage_ck<S: crate::store::Store>(m: &mut crate::mind::Mind<S>, c: &mut Cx) { m.forage_rate.ck(c); m.forage_fed.ck(c); }
/// `Config::quarter`'s state (`Mind::legs`), likewise: at most `LEGS_MAX` legs, each on the ground a layer could have.
pub fn legs_ck<S: crate::store::Store>(m: &mut crate::mind::Mind<S>, c: &mut Cx) {
    use crate::quarter::{Leg, LEGS_MAX};
    let crate::quarter::Legs { now, past, n } = &mut m.legs;
    let leg = |l: &mut Leg, c: &mut Cx| { l.from.0.ck(c); l.from.1.ck(c); l.to.0.ck(c); l.to.1.ck(c); l.at.ck(c); };
    let none = Leg { from: (0, 0), to: (0, 0), at: 0 };
    let mut on = now.is_some();
    on.ck(c);
    if c.reading { *now = on.then_some((0, none)); }
    if let Some((food, l)) = now { food.ck(c); leg(l, c); }
    let k = c.len(past.len());
    if c.reading {
        if c.bad() { return; }
        if k > LEGS_MAX { c.fail("a mind that remembers too many of its own tracks"); return; }
        *past = vec![none; k];
    }
    for l in past.iter_mut() { leg(l, c); }
    n.ck(c);
    if !c.reading || c.bad() { return; }
    let at = |p: (i32, i32)| (0..1 << 24).contains(&p.0) && (0..1 << 24).contains(&p.1);
    if !past.iter().chain(now.iter().map(|x| &x.1)).all(|l| at(l.from) && at(l.to)) { c.fail("a remembered track out of range"); }
}
/// `Config::new_ground`'s state (`Mind::ground`), likewise: written by the layer that turns it on. A file
/// may come from anyone: the lists are bounded, and cells and pay must be ones a mind could hold.
pub fn ground_ck<S: crate::store::Store>(m: &mut crate::mind::Mind<S>, c: &mut Cx) {
    let crate::ground::Grounds { known, looked, hope, trip, net } = &mut m.ground;
    for v in [&mut *known, &mut *looked] {
        let n = c.len(v.len());
        if c.reading {
            if c.bad() { return; }
            if n > crate::ground::GROUNDS_MAX { c.fail("a mind that remembers too many grounds"); return; }
            *v = vec![(0, 0, 0, 0); n];
        }
        for (x, y, pays, tick) in v.iter_mut() { x.ck(c); y.ck(c); pays.ck(c); tick.ck(c); }
    }
    hope.ck(c); trip.ck(c); net.ck(c);
    if !c.reading || c.bad() { return; }
    let cell = |x: i32, y: i32| (0..1 << 15).contains(&x) && (0..1 << 15).contains(&y);
    let pay = |p: i64| (0..1 << 48).contains(&p);
    if !known.iter().chain(&*looked).all(|e| cell(e.0, e.1) && pay(e.2)) || !trip.is_none_or(|t| cell(t.0, t.1)) || !hope.is_none_or(|h| pay(h.0)) || !pay(*net) { c.fail("a remembered ground out of range"); }
}
// (`found_empty` is only in use with `Config::empty_memory`, which only the stand-in world turns
// on; its checkpoints save it, `wild::save`. Village checkpoints keep their format.)

// ------------------------------------------------------------------ talk, the hunt

fresh!(crate::people::talk::Ref { landmark, dir, band });
fresh!(crate::people::talk::Drawn { landmark, dx, dy });
fresh!(crate::people::talk::Content { refs, drawn, conf, via, dry });
units!(crate::people::talk::Role [Drive, Wait]);
impl Ck for crate::people::talk::Target {
    fn ck(&mut self, c: &mut Cx) {
        use crate::people::talk::Target as T;
        let k = c.v(matches!(self, T::Person(_)) as i64);
        if c.reading { *self = match k { 0 => T::Deer, 1 => T::Person(0), _ => { c.fail("an unknown target"); return; } }; }
        if let T::Person(j) = self { j.ck(c); }
    }
    fn blank() -> Option<Self> { Some(crate::people::talk::Target::Deer) }
}
fresh!(crate::people::talk::Plan { rev, by, target, at, roles, via });
fresh!(crate::people::talk::FoodTell { place, refs, kj, via });
fresh!(crate::people::talk::PlaceTell { what, place, refs, n, age, band });
impl Ck for crate::people::talk::Say {
    fn ck(&mut self, c: &mut Cx) {
        use crate::people::talk::{Content, Plan, Say as S, Target};
        let blank_c = || Content { refs: vec![], drawn: vec![], conf: 0, via: None, dry: false };
        let blank_p = || Plan { rev: 0, by: 0, target: Target::Deer, at: vec![], roles: vec![], via: None };
        let k = c.v(match self { S::AskWater => 0, S::Tell(_) => 1, S::Remind(_) => 2, S::Thanks => 3, S::Correct(_) => 4, S::AskOther(_) => 5, S::TellOther(..) => 6, S::Help => 7, S::Propose(_) => 8,
            S::Agree(_) => 9, S::Decline(_) => 10, S::Signal => 11, S::Caught => 12, S::Warn(_) => 13, S::Gossip { .. } => 14, S::AskFood => 15, S::TellFood(_) => 16, S::AskPlace(_) => 17, S::TellPlace(_) => 18, S::Name(..) => 19 });
        if c.reading {
            *self = match k { 0 => S::AskWater, 1 => S::Tell(blank_c()), 2 => S::Remind(blank_c()), 3 => S::Thanks, 4 => S::Correct(blank_c()), 5 => S::AskOther(0), 6 => S::TellOther(0, blank_c()), 7 => S::Help,
                8 => S::Propose(blank_p()), 9 => S::Agree(0), 10 => S::Decline(0), 11 => S::Signal, 12 => S::Caught, 13 => S::Warn(blank_p()), 14 => S::Gossip { about: 0, good: false }, 15 => S::AskFood,
                16 => S::TellFood(crate::people::talk::FoodTell { place: 0, refs: vec![], kj: 0, via: false }), 17 => S::AskPlace(0),
                18 => S::TellPlace(crate::people::talk::PlaceTell { what: 0, place: 0, refs: vec![], n: 0, age: 0, band: 0 }), 19 => S::Name(0, 0, 0, 0), _ => { c.fail("an unknown utterance"); return; } };
        }
        match self {
            S::Tell(x) | S::Remind(x) | S::Correct(x) => x.ck(c),
            S::AskOther(w) => w.ck(c),
            S::TellOther(w, x) => { w.ck(c); x.ck(c); }
            S::Propose(p) | S::Warn(p) => p.ck(c),
            S::Agree(r) | S::Decline(r) => r.ck(c),
            S::Gossip { about, good } => { about.ck(c); good.ck(c); }
            S::TellFood(t) => t.ck(c),
            S::AskPlace(w) => w.ck(c),
            S::TellPlace(t) => t.ck(c),
            S::Name(w, h, b, d) => { w.ck(c); h.ck(c); b.ck(c); d.ck(c); }
            _ => {}
        }
    }
    fn blank() -> Option<Self> { Some(crate::people::talk::Say::AskWater) }
}
fresh!(crate::hunt::hunter::Know { deer_kind, deer, drive, wait, signal, broken, betrayal });
fresh!(crate::hunt::hunter::Held { node, rev, by, target, role, place, at, tgt, members, formed, signal, agreed, solo });
fresh!(crate::hunt::hunter::Lead { rev, said_at, declined, agreed, signalled, replans, breaches_seen, gave_up });
fresh!(crate::hunt::hunter::Log { decisions, events, moved, reactions, warned_at, improvised, improvised_at, replan_at });
units!(crate::hunt::procs::Doing [Drive, Wait, Stalk]);
fresh!(crate::hunt::procs::Proc { doing, node, goal, route, since, planned_on, arrived, saw });
fresh!(crate::hunt::procs::Log4 { entered, re_entered, left, plans, ops, ticks, idle_ticks, won, lost, reports, steer_fuel, blamed_breach });
fresh!(crate::hunt::procs::Stage4 { plan_routes, steer, proc, cues, log, principled });
fresh!(crate::hunt::hunter::Hunter { k, lead, solo, plan, against_me, book, warn, caution, heard, out, log, seen_breaches, verdict, blamed, last_xy, habit, struck, in_sight, s4, deer_id });
fresh!(crate::village::life::Stats { thinks, skipped, woken, gossip_said, gossip_heard, hunts_led, surprised, solo });
fresh!(crate::village::life::Life { every, base_every, led_at, plan_seen, stats, thought, no_gossip });

// ------------------------------------------------------------------ the world

units!(crate::people::world::Kind [Ash, Bryn, Cai, Dee, Water, Rock, Windmill, Oak, Hut, Note, DryFresh, DryOld, Boar, Deer, Berry, Fox]);
fresh!(crate::people::world::Thing { id, kind, name, x, y, alive });
fresh!(crate::people::world::Note { id, x, y, holder, content, writer });
fresh!(crate::people::world::Person { x, y, px, py, thirst, asleep, drinks, pain, gored, first_drink, away });
fresh!(crate::people::world::Beast { x, y, px, py, pain, asleep, struck, braced, gored, routed });
fresh!(crate::people::world::Deer { x, y, px, py, hunger, asleep, caught, ran, missed, escaped });
fresh!(crate::people::world::Utterance { tick, speaker, x, y, vol, to, say });
fresh!(crate::people::world::Bush { id, servings, max, regrow });
fresh!(crate::people::world::FoxBody { x, y, px, py, hunger, asleep, meals });
fresh!(crate::people::world::VillageState { hunger, meals, bushes, foxes, voice, heal, deer_home, feasts, boar_hunger, boar_meals });
fresh!(crate::people::seasons::Seasons { bushes });
fresh!(crate::people::rhythms::Rhythms { cold, lonely, dirty, ripe, rate });
impl Ck for crate::people::world::Event {
    fn ck(&mut self, c: &mut Cx) {
        use crate::people::world::Event as E;
        let k = c.v(match self { E::Dusk => 0, E::Night => 1, E::SetThirst { .. } => 2, E::DrySpring => 3, E::AgeHollow => 4, E::Put { .. } => 5, E::Lead { .. } => 6, E::LoseNotes { .. } => 7, E::MoveNote { .. } => 8,
            E::Away { .. } => 9, E::PutBoar { .. } => 10, E::Back { .. } => 11, E::DryWater { .. } => 12, E::Refill { .. } => 13, E::AgeAt { .. } => 14 });
        if c.reading {
            *self = match k { 0 => E::Dusk, 1 => E::Night, 2 => E::SetThirst { who: 0, v: 0 }, 3 => E::DrySpring, 4 => E::AgeHollow, 5 => E::Put { who: 0, x: 0, y: 0 }, 6 => E::Lead { who: 0, by: 0, until: 0 }, 7 => E::LoseNotes { who: 0 },
                8 => E::MoveNote { id: 0, x: 0, y: 0 }, 9 => E::Away { who: 0 }, 10 => E::PutBoar { b: 0, x: 0, y: 0 }, 11 => E::Back { who: 0, x: 0, y: 0 }, 12 => E::DryWater { id: 0 }, 13 => E::Refill { id: 0 }, 14 => E::AgeAt { id: 0 }, _ => { c.fail("an unknown event"); return; } };
        }
        match self {
            E::SetThirst { who, v } => { who.ck(c); v.ck(c); }
            E::Put { who, x, y } | E::Back { who, x, y } => { who.ck(c); x.ck(c); y.ck(c); }
            E::Lead { who, by, until } => { who.ck(c); by.ck(c); until.ck(c); }
            E::LoseNotes { who } | E::Away { who } => who.ck(c),
            E::MoveNote { id, x, y } => { id.ck(c); x.ck(c); y.ck(c); }
            E::PutBoar { b, x, y } => { b.ck(c); x.ck(c); y.ck(c); }
            E::DryWater { id } | E::Refill { id } | E::AgeAt { id } => id.ck(c),
            _ => {}
        }
    }
    fn blank() -> Option<Self> { Some(crate::people::world::Event::Dusk) }
}
// (`stand`, decision 25, isn't written: no checkpointed run uses it, and the stand-in world's scenes
// set it from each feed. Read back, it is `None`, so the files are unchanged.)
impl Ck for crate::people::world::World {
    fn ck(&mut self, c: &mut Cx) {
        let crate::people::world::World { seed, tick, things, notes, people, air, script, log, next_id, night_now, dusk, dusk_at, leads, said, boars, deer, meadows, cover, still, blows, los, village, size, seasons, light_drowsy, dim_at, rhythms, smell, dozing, stand: _, debt: _, drowsy_by: _ } = self;
        seed.ck(c); tick.ck(c); things.ck(c); notes.ck(c); people.ck(c); air.ck(c); script.ck(c); log.ck(c); next_id.ck(c); night_now.ck(c); dusk.ck(c); dusk_at.ck(c); leads.ck(c); said.ck(c); boars.ck(c); deer.ck(c); meadows.ck(c); cover.ck(c); still.ck(c); blows.ck(c); los.ck(c); village.ck(c); size.ck(c); seasons.ck(c); light_drowsy.ck(c); dim_at.ck(c); rhythms.ck(c); smell.ck(c); dozing.ck(c);
    }
    fn blank() -> Option<Self> {
        Some(crate::people::world::World { seed: Ck::blank()?, tick: Ck::blank()?, things: Ck::blank()?, notes: Ck::blank()?, people: Ck::blank()?, air: Ck::blank()?, script: Ck::blank()?, log: Ck::blank()?, next_id: Ck::blank()?, night_now: Ck::blank()?, dusk: Ck::blank()?, dusk_at: Ck::blank()?, leads: Ck::blank()?, said: Ck::blank()?, boars: Ck::blank()?, deer: Ck::blank()?, meadows: Ck::blank()?, cover: Ck::blank()?, still: Ck::blank()?, blows: Ck::blank()?, los: Ck::blank()?, village: Ck::blank()?, size: Ck::blank()?, seasons: Ck::blank()?, light_drowsy: Ck::blank()?, dim_at: Ck::blank()?, rhythms: Ck::blank()?, smell: Ck::blank()?, dozing: Ck::blank()?, stand: None, debt: vec![], drowsy_by: vec![] })
    }
}

// ------------------------------------------------------------------ the people

units!(crate::people::person::Medium [Speak, Note, Map]);
fresh!(crate::people::person::Traits { honesty, helpful });
fresh!(crate::people::person::Told { thing, place, from, via, note, overheard, drawn, est, tol, at, times, arrived, confirmed, dry, self_contradiction, corrected, trust_before, landmark_checks, dry_claim, blamed, conflict, verdict_ev });
fresh!(crate::people::person::Rel { base_t, base_w, rt, st, rw, sw });
fresh!(crate::people::api::Entity { node, id, first, last, at, seen, cells, gaps });
fresh!(crate::people::api::Entities { list });
fresh!(crate::people::tom::Flu { r, s, day, n });
impl Ck for crate::people::tom::Models {
    // As the dense list it was: every slot's model, untouched ones too.
    fn ck(&mut self, c: &mut Cx) {
        if !c.reading { c.len(self.len()); for j in 0..self.len() { let mut m = self[j].clone(); m.ck(c); } return; }
        let mut v: Vec<crate::people::tom::Model> = vec![];
        v.ck(c);
        if !c.bad() { *self = crate::people::tom::Models::from_dense(v); }
    }
    fn blank() -> Option<Self> { Some(crate::people::tom::Models::default()) }
}
fresh!(crate::people::tom::Model { sched, next, want, place, voted, seen, checked, asked, hits, misses, odd, close });
fresh!(crate::people::stage5::S5Stats { questions, by_habit, thought, refused, think_visits, habit_fuel, tell_fuel, sleep_fuel, right_think, scored_think, right_habit, scored_habit, came, right_shadow, scored_shadow, right_last, scored_last });
fresh!(crate::people::bighabit::Origin { grown, night, drive, tod, target, good, n });
fresh!(crate::people::bighabit::Pending { place, who, until, arrived });
fresh!(crate::people::bighabit::HStat { fired, fire_sum, pushed, followed, overridden, kept, broken, lapsed, refused, asks, ask_fuel, observe_fuel, forget_fuel, answered, revived, pushed_away, followed_away, told, stood, stood_cut,
    woke_pushed, relearned, woke_strength, after_wake_pushed, after_wake_followed, woke_at, after_wake_pushed_away, after_wake_followed_away, first_dormant });
fresh!(crate::people::bighabit::BigHabits { habits, bounds, push_bound, at_bound, node, from, ins, last_fire, pending, fired_now, seen_told, body, path, stats, out, watch, quiet, listen, pace, cheap, acts, rh, rbody, here_since, origin, stand, saved_cut, stored, access, pushed_now });
fresh!(crate::people::chains::EpExt { tod, rd, warmed, met, washed, good_at, hashed, arr_at });
fresh!(crate::people::chains::Ep { start, ctx, chain, drives, absent, from, from_water, kind, target, arrived, ate, drank, slept, saw, surprised, end, toward, ext });
fresh!(crate::people::chains::Tally { p, target, who, n, good, first, last });

fresh!(crate::people::grow::Grow { dn, ctx, hit, out, out_any, all, made, units, billed, billed_rec, null_key });
// The habit studies' counters (measures only, never hashed or read by a mind). `FORM_DENSE`: they
// sit where they sat in the mind, a blank set for a mind that holds none (so those files are
// unchanged). `FORM`: after the chains, only for a mind that holds them (a flag, then the
// counters). A run that keeps them outside its minds puts them back before a save
// (`wild::Sim::studies_in`); one that doesn't keep them saves none.
impl Ck for crate::people::chains::Chains {
    fn ck(&mut self, c: &mut Cx) {
        let form = c.form;
        if c.reading && form < FORM && self.study.is_none() { self.study = Some(Box::default()); }
        let mut none = crate::people::chains::Study::default();
        let crate::people::chains::Chains { cur, done, back, table, body, stats, rbody, ext_on, grow, study, out: _, held_out: _ } = self;
        let mut has = study.is_some();
        let st: &mut crate::people::chains::Study = match study.as_deref_mut() { Some(b) => b, None => &mut none };
        let mut skip = crate::people::chains::Study::default();
        // (In `FORM`, the counters' old places are left out.)
        let inline: &mut crate::people::chains::Study = if form < FORM { st } else { &mut skip };
        cur.ck(c); done.ck(c); back.ck(c); table.ck(c); body.ck(c);
        let crate::people::chains::ChainStats { eps, dropped, units, max_day_bytes, day_bytes_sum, days, ctx, ctx_good, generic_rep5, toward_in, pairs_in, toward_out, pairs_out } = stats;
        eps.ck(c); dropped.ck(c); units.ck(c); max_day_bytes.ck(c); day_bytes_sum.ck(c); days.ck(c); ctx.ck(c); ctx_good.ck(c);
        if form < FORM { inline.months.ck(c); } generic_rep5.ck(c); if form < FORM { inline.full.ck(c); }
        toward_in.ck(c); pairs_in.ck(c); toward_out.ck(c); pairs_out.ck(c);
        rbody.ck(c); ext_on.ck(c); grow.ck(c);
        if form < FORM { inline.tod_full.ck(c); return; }
        has.ck(c);
        if !has { if c.reading { *study = None; } return; }
        let st = study.get_or_insert_with(Box::default);
        st.months.ck(c); st.full.ck(c); st.tod_full.ck(c);
    }
    fn blank() -> Option<Self> { Some(crate::people::chains::Chains::new()) }
}
fresh!(crate::people::rhythms::Cons { smelt_today, fire_tonight, fire_evenings, at_fire_tonight, smelt, met_at_fire, missed });
fresh!(crate::people::judged::Judged { seen, came, last_xy, close_kept, close_broken, null_kept, null_broken, talk_kept, talk_broken });
fresh!(crate::people::seeds::Seeds { fire, smell, nap, others_min, rates, levels, pace, start, napped });
fresh!(crate::people::stagee::Clear { margin, start, pace, prev_skipped, thinks, skips, skip_surprised });
fresh!(crate::people::stagee::Distance { seen, came, last_xy, slow, fast, days, away, welcomed, log, flagged_tonight, flags, checks });
fresh!(crate::people::stagee::Clock { shift, start, pace, napped, nap_ticks, all });
fresh!(crate::people::stagee::Mimic { null, last_xy, averse, tolerant, at_fire, away, seen_averse, seen_tolerant });
inplace!(crate::people::stage5::Stage5 {
    tod, ents, models, belt, told, asked_at, cues, answer, wondered, stats, ev_about, flu, flu_stats, big, chains, rh_floor, met_today, cons, judged, seeds, clear, distance, clock, mimic,
} skip { cfg });
inplace!(crate::people::person::Person {
    i, m, traits, medium, lex, pnode, told, notes, owe_thanks, corrected_to, model_on, merged_told, offload, last_ask, said, reads, groundings_failed, pending, curious, away, seen_d,
    hunt, village, rel, heard_buf, s5,
} skip { ids } around |_p, _c| {} { if _c.reading { let now = _c.now; _c.sound(|| super::sound::person(_p, now)); } });
inplace!(crate::people::sim::Valley { w, folk, beasts, deer_minds, fox_minds, every_applied } skip { record, frames, snapshots, brain_ns });

// The macros, for other modules' types (the stand-in world's checkpoints, `wild::save`).
pub(crate) use fresh;
pub(crate) use inplace;
pub(crate) use units;
