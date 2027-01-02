//! What a mind read from a file must hold to, checked once as it is read: a file may come from
//! anyone, and may be damaged.
//!
//! The thinking code indexes by what a mind holds (nodes, links, places, kinds of thing) and
//! bounds what it multiplies, and it checks neither again on every tick. So every index, count,
//! order and amount it relies on is checked here, at the load. What doesn't fit is refused, with
//! the reason; nothing is mended.

use crate::graph::{link_key, link_pos, link_src, lt, Anchor, LinkKey};
use crate::habits::lang::Cell;
use crate::habits::run::{Habit, St};
use crate::mind::{Action, Dormant, Mind, Percept, Report, Seen, MAX_DT};
use crate::store::{Added, Base, Overlay, Runtime, Sparse, Store};
use crate::think::Form;
use crate::think2::A_CAP;

/// Farthest from the corner of its map, in cells, that a mind can place anything: the square of
/// the distance between two such points fits an `i32`.
pub const REACH: i32 = 16_383;
/// Most links out of one node in a file. A link's key has room for twice as many, and a mind goes
/// on adding links after it is read.
pub const LINKS_MAX: usize = 1 << 15;
/// Amounts with no range of their own (a score, an injection, a body's feeling): a thousand of
/// them fit an `i32`.
const AMOUNT: i32 = 1 << 20;
/// Running totals (work done, novelty, what eating pays).
const TOTAL: i64 = 1 << 48;

type Sound = Result<(), &'static str>;
fn must(ok: bool, why: &'static str) -> Sound { if ok { Ok(()) } else { Err(why) } }
fn rising<T, K: Ord>(v: &[T], k: impl Fn(&T) -> K) -> bool { v.windows(2).all(|w| k(&w[0]) < k(&w[1])) }
fn spot(x: i32, y: i32) -> bool { (-REACH..=REACH).contains(&x) && (-REACH..=REACH).contains(&y) }
fn permille(x: i32) -> bool { (0..=1000).contains(&x) }
fn amount(x: i32) -> bool { (-AMOUNT..=AMOUNT).contains(&x) }
fn total(x: i64) -> bool { (-TOTAL..=TOTAL).contains(&x) }

// ------------------------------------------------------------------ the store

/// The anchors, before anything is sized by them.
pub(crate) fn anchors(o: &Overlay, base: &Base) -> Sound {
    must(o.val.len() >= base.len(), "a mind with fewer nodes than its kind is born with")?;
    must(u32::try_from(o.val.len()).is_ok(), "a mind with too many nodes")?;
    must(o.val.iter().all(|v| (-1000..=1000).contains(v)), "a feeling past its range")?;
    must(rising(&o.anchors, |a| a.0), "anchors out of order")?;
    must(o.anchors.last().is_none_or(|a| (a.0 as usize) < o.val.len()), "an anchor for a node that isn't there")?;
    must(o.anchors.iter().all(|a| { let (x, y) = a.1.xy(); spot(x, y) }), "an anchor off the map")
}
/// The mind's own nodes, and its changes to the links it was born with.
pub(crate) fn nodes(o: &Overlay, base: &Base) -> Sound {
    let own = o.val.len() - base.len();
    must(o.new_tags.len() == own && o.new_keys.len() == own && o.new_names.len() == own, "a mind's own nodes disagree in number")?;
    for s in [&o.slow, &o.lval] { sparse(s)?; must(at_links(s, |u| base.degree(u)), "a weight for a link that isn't there")?; }
    must(o.slow.vals.iter().all(|w| (0..=1000).contains(w)), "a link's weight past its range")?;
    must(o.lval.vals.iter().all(|w| (-1000..=1000).contains(w)), "a link's feeling past its range")
}
/// The links it added itself, before they are laid out by node.
pub(crate) fn added(list: &[Added], nodes: usize, base: &Base) -> Sound {
    must(list.windows(2).all(|w| w[0].src <= w[1].src), "added links out of order")?;
    for a in list {
        must((a.src as usize) < nodes && (a.to as usize) < nodes, "a link from or to a node that isn't there")?;
        link(a.ty, a.w, a.lval)?;
    }
    must(list.chunk_by(|a, b| a.src == b.src).all(|l| l.len() + base.degree(l[0].src) <= LINKS_MAX), "a node with too many links")
}
/// The fast weights, once every link is in place.
pub(crate) fn fast(r: &Runtime) -> Sound {
    sparse(&r.fast)?;
    must(at_links(&r.fast, |u| r.base.degree(u) + r.ov.own_degree(u)), "a weight for a link that isn't there")?;
    must(r.fast.vals.iter().all(|w| (-1000..=1000).contains(w)), "a link's weight past its range")
}
fn link(ty: u8, w: i16, lval: i16) -> Sound {
    must((ty as usize) < lt::COUNT, "an unknown kind of link")?;
    must((0..=1000).contains(&w) && (-1000..=1000).contains(&lval), "a link's weight or feeling past its range")
}
fn sparse(s: &Sparse) -> Sound {
    must(s.keys.len() == s.vals.len(), "weights and links that disagree in number")?;
    must(rising(&s.keys, |k| *k), "weights out of order")
}
/// Is every key a link its node has? (`degree` of a node, asked once a node.)
fn at_links(s: &Sparse, degree: impl Fn(u32) -> usize) -> bool {
    s.keys.chunk_by(|a, b| a >> crate::graph::LINK_BITS == b >> crate::graph::LINK_BITS).all(|ks| {
        let last: LinkKey = ks[ks.len() - 1];
        let u = link_src(last);
        link_key(u, link_pos(last)) == last && link_pos(last) < degree(u)
    })
}

// ------------------------------------------------------------------ habits

/// A habit's state against its description.
pub(crate) fn habit(h: &Habit) -> Sound {
    must(h.slots.len() == h.desc.slots.len(), "a habit's state doesn't fit its description")?;
    for (d, s) in h.desc.slots.iter().zip(&h.slots) {
        match (d.cell, s) {
            (Cell::Ring(n), St::R(r)) => must(r.recs.len() <= n as usize && (r.head == 0 || r.head < r.recs.len()), "a habit's record past its end")?,
            (Cell::Ring(_), _) | (_, St::R(_)) => return Err("a habit's state doesn't fit its description"),
            (_, St::T(t)) => must(t.keys.len() == t.cells.len() && rising(&t.keys, |k| *k), "a habit's table out of order")?,
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ the mind

/// The sizes everything in a mind is held against, and the time of the save.
struct Held { nodes: usize, places: usize, kinds: usize, now: u32 }
impl Held {
    fn of(m: &Mind<Runtime>, now: u32) -> Held { Held { nodes: m.store.len(), places: m.place_nodes.len(), kinds: m.kinds.len(), now } }
    fn node(&self, n: u32) -> bool { (n as usize) < self.nodes }
    /// A node, or `u32::MAX` for none.
    fn node_or_none(&self, n: u32) -> bool { n == u32::MAX || self.node(n) }
    fn all<'a>(&self, v: impl IntoIterator<Item = &'a u32>) -> Sound { must(v.into_iter().all(|&n| self.node(n)), "a node that isn't there") }
    fn amounts(&self, v: &[(u32, i32)]) -> Sound { must(v.iter().all(|x| self.node(x.0)), "a node that isn't there")?; must(v.iter().all(|x| amount(x.1)), "an amount past its range") }
    fn past(&self, t: u32) -> Sound { must(t <= self.now, "a memory from after the save") }
    fn kind(&self, k: u16) -> Sound { must((k as usize) < self.kinds, "an unknown kind of thing") }
    fn place(&self, p: usize) -> Sound { must(p < self.places, "a place that isn't there") }
    fn seen(&self, s: &Seen) -> Sound { self.kind(s.kind)?; must(spot(s.x, s.y), "a thing seen off the map") }
    fn percept(&self, p: &Percept) -> Sound {
        self.kind(p.kind)?;
        if let Some(pi) = p.place { self.place(pi)?; }
        must(self.node(p.node), "a node that isn't there")?;
        must(spot(p.x, p.y), "a thing seen off the map")?;
        must(amount(p.expected) && amount(p.error) && amount(p.moved), "an amount past its range")
    }
    fn action(&self, a: &Action) -> Sound {
        let ok = match *a {
            Action::WalkTo { x, y } | Action::Charge { x, y, .. } => spot(x, y),
            Action::Flee { from_x, from_y, speed } => spot(from_x, from_y) && permille(speed),
            _ => true,
        };
        must(ok, "an act off the map")
    }
    /// An expectation row: a value for each kind of thing, still and coming closer.
    fn row(&self, r: &crate::mind::Row) -> Sound {
        must(r.len() == self.kinds * 2, "expectations that don't fit the kinds of thing there are")?;
        must(r.iter().all(|e| (-1000..=1000).contains(e)), "an expectation past its range")
    }
}

/// A whole mind, just read, in a file saved at tick `now` (`u32::MAX`: not known here).
pub(crate) fn mind(m: &Mind<Runtime>, now: u32) -> Sound {
    let h = Held::of(m, now);
    settings(m)?;
    map(m, &h)?;
    cold(m, &h)?;
    state(m, &h)?;
    report(&m.last, &h)?;
    // (`Config::no_gain`: the things gone for, as `mind::NoGain` says.)
    must(m.no_gain.len() <= crate::mind::NOGAIN_KEEP, "more things gone for than a mind keeps")?;
    for g in &m.no_gain {
        h.past(g.since)?; h.past(g.last)?;
        must((0..=crate::mind::NOGAIN_MAX).contains(&g.doubt) && (0..=AMOUNT).contains(&g.need) && (0..=AMOUNT).contains(&g.best), "a thing gone for past its range")?;
    }
    for s in &m.buffered {
        h.past(s.tick)?;
        let b = &s.body;
        must(spot(b.x, b.y), "a body off the map")?;
        must([b.hunger, b.pain, b.drowsy, b.hunger2, b.debt].iter().chain(&b.rh).all(|&x| amount(x)), "a body's feeling past its range")?;
        for e in &s.seen { h.seen(e)?; }
        h.amounts(&s.cues)?;
        for &(n, x, y) in &s.alarms { h.all([&n])?; must(spot(x, y), "an alarm off the map")?; }
        must(s.smell.iter().all(|x| amount(x.1)), "an amount past its range")?;
    }
    Ok(())
}

/// Its settings: what the thinking divides by, loops over or asserts.
fn settings(m: &Mind<Runtime>) -> Sound {
    let p = &m.params;
    must(p.min_act >= 1 && p.min_act <= p.max_act && p.max_act <= A_CAP && permille(p.persist) && permille(p.carry_spread) && permille(p.hop_decay) && (0..=131_071).contains(&p.budget), "thinking's settings past their range")?;
    must((1..=64).contains(&(p.hops as i64)) && (0..=64).contains(&(p.settle as i64)) && amount(p.settle_margin) && amount(p.skip_margin) && p.settle_margin >= 0 && p.skip_margin >= 0, "thinking's settings past their range")?;
    must((p.ws_k as u64) < 1 << 16 && (p.frontier as u64) < 1 << 16 && (p.active_cap as u64) < 1 << 16, "thinking's settings past their range")?;
    let c = &m.cfg;
    must((1..=1000).contains(&c.sleep_keep) && c.own_fade.iter().all(|&f| f <= 1000) && amount(c.walk_cost) && c.walk_cost >= 0, "a mind's settings past their range")?;
    let g = &m.geo;
    must((0..=REACH).contains(&g.sight) && (0..=REACH).contains(&g.place_radius) && (1..=REACH + 1).contains(&g.grid_w) && (1..=REACH + 1).contains(&g.grid_h), "a map past its range")?;
    must(permille(m.temperament.reactivity) && permille(m.temperament.aggression), "a temperament past its range")?;
    must(m.every <= 1 << 16 && m.phase <= 1 << 30 && m.dt <= MAX_DT && permille(m.depth_cut), "a mind's pace past its range")?;
    must(m.spare_places <= 1 << 16 && spot(m.unlearnt as i32, 0), "spare places past their range")?;
    if let Some(s) = &m.small {
        must(*s.table.desc == *crate::small::Small::new(1, false).table.desc, "a small brain of another make")?;
        must(s.stride >= 1 && (0..=TOTAL).contains(&s.bound), "a small brain's settings past their range")?;
    }
    Ok(())
}

/// Its places and things, and what it expects of them.
fn map(m: &Mind<Runtime>, h: &Held) -> Sound {
    h.all(&m.place_nodes)?;
    must(m.place_nodes.iter().all(|&n| matches!(m.store.ov.anchor(n), Some(Anchor::Place { .. }))), "a place that is nowhere")?;
    must(distinct(m.place_nodes.iter().copied()), "two places that are one")?;
    must(m.expect.len() == h.places, "places and expectations that disagree in number")?;
    for r in &m.expect { h.row(r)?; }
    must(m.entity_nodes.len() == m.entity_kinds.len(), "things and their kinds that disagree in number")?;
    h.all(m.entity_nodes.iter().map(|e| &e.1))?;
    must(distinct(m.entity_nodes.iter().map(|e| e.1)), "two things that are one")?;
    for &k in &m.entity_kinds { h.kind(k)?; }
    must(m.volatility.len() == h.kinds && m.familiar.len() <= h.kinds, "a mind that doesn't fit the kinds of thing there are")?;
    must(m.volatility.iter().chain(&m.familiar).all(|&v| (0..=1000).contains(&v)), "a habituation past its range")?;
    must(m.place_seen.len() <= h.places && m.place_seen.iter().all(|&n| n <= m.nights), "a place seen on a night still to come")?;
    for v in [&m.feelings, &m.food2, &m.spent, &m.rel_to] { h.all(v)?; }
    for v in [&m.social, &m.named, &m.stored_nodes] { h.all(v)?; must(rising(v, |n| *n), "a list of nodes out of order")?; }
    must(m.young_from as usize <= h.nodes, "a node that isn't there")
}
fn distinct(v: impl Iterator<Item = u32>) -> bool { let mut v: Vec<u32> = v.collect(); v.sort_unstable(); rising(&v, |n| *n) }

/// Its dormant nodes. They come back with every link they had, so those count for their nodes now.
fn cold(m: &Mind<Runtime>, h: &Held) -> Sound {
    if m.cold.is_empty() { return Ok(()); }
    must(rising(&m.cold, |d: &Dormant| d.node), "dormant nodes out of order")?;
    let mut asleep = vec![0usize; h.nodes];
    for d in &m.cold {
        must(h.node(d.node), "a dormant node that isn't there")?;
        must(d.since <= m.nights, "a node dormant since a night still to come")?;
        must(d.anchor.is_none_or(|a| { let (x, y) = a.xy(); spot(x, y) }), "an anchor off the map")?;
        let x = d.thaw();
        must((-1000..=1000).contains(&x.val), "a feeling past its range")?;
        if let Some(pi) = d.place {
            must(m.place_nodes.get(pi as usize) == Some(&d.node) && matches!(d.anchor, Some(Anchor::Place { .. })), "a dormant place that isn't there")?;
            h.row(&x.expect)?;
        }
        if let Some((_, k)) = x.entity { h.kind(k)?; }
        for &(o, ty, w, lv) in x.out.iter().chain(&x.inl) { must(h.node(o), "a link from or to a node that isn't there")?; link(ty, w, lv)?; }
        asleep[d.node as usize] += x.out.len();
        for l in &x.inl { asleep[l.0 as usize] += 1; }
    }
    must((0..h.nodes as u32).all(|u| asleep[u as usize] == 0 || asleep[u as usize] + m.store.base.degree(u) + m.store.ov.own_degree(u) <= LINKS_MAX), "a node with too many links")
}

/// What it has in mind, feels and is about to do.
fn state(m: &Mind<Runtime>, h: &Held) -> Sound {
    let act = &m.st.act;
    must(rising(act, |a| a.0), "thoughts out of order")?;
    must(act.last().is_none_or(|a| h.node(a.0)) && act.iter().all(|a| (0..=A_CAP).contains(&a.1)), "a thought past its range")?;
    let d = &m.mods;
    must([d.hunger, d.arousal, d.fatigue, d.stress, d.focus, d.hunger2, d.courage].iter().all(|&x| permille(x)) && (-1000..=1000).contains(&d.mood), "a mood past its range")?;
    must(h.node_or_none(d.intent) && h.node_or_none(d.ally), "a node that isn't there")?;
    must(m.pin_arousal.is_none_or(permille) && m.pin_mood.is_none_or(|x| (-1000..=1000).contains(&x)), "a mood past its range")?;
    for e in &m.episodes {
        h.past(e.tick)?; h.all(&e.place)?; h.amounts(&e.ws)?;
        must((-1000..=1000).contains(&e.valence) && permille(e.arousal), "a memory's feeling past its range")?;
    }
    h.all(&m.goal)?; h.all(&m.held.intent)?;
    must(amount(m.flee_left) && amount(m.prev_pain) && spot(m.flee_from.0, m.flee_from.1), "a flight past its range")?;
    if let Some(z) = m.puzzle { h.place(z.place)?; h.kind(z.kind)?; h.past(z.since)?; must(amount(z.strength), "an amount past its range")?; }
    must(m.search_wp.is_none_or(|p| spot(p.0, p.1)) && m.search_n < 1 << 30, "a search off the map")?;
    let c = &m.consol;
    must([c.last_units, c.total_units, c.moved, c.lost, c.forced, m.day_novelty, m.charged].iter().all(|&x| total(x)), "a total past its range")?;
    if let Some(t) = m.last_think { h.past(t)?; }
    let w = &m.held;
    if let Some((t, n)) = w.dropped { h.all([&n])?; h.past(t)?; }
    if let Some(b) = w.boost { h.amounts(&[b])?; }
    if let Some((n, x, y, t)) = w.alarm { h.all([&n])?; h.past(t)?; must(spot(x, y), "an alarm off the map")?; }
    let answer = |r: u8| r <= crate::mind::R_AID;
    must(w.response.is_none_or(answer) && w.last_scores.iter().all(|s| answer(s.0) && amount(s.1)) && w.pin_stress.is_none_or(permille), "an answer to danger past its range")?;
    for e in &m.plan.expects {
        h.all([&e.intent, &e.node])?;
        must(spot(e.x, e.y) && amount(e.tol) && amount(e.pace) && amount(e.w), "a plan off the map")?;
    }
    h.all(&m.plan.broken)?;
    for b in &m.plan.breaches { h.past(b.0)?; h.all([&b.1])?; must(amount(b.2) && b.3 <= crate::mind::BREACH_MISSING, "a broken plan past its range")?; }
    for o in &m.procs.offers { h.all([&o.node])?; must(spot(o.x, o.y), "an offer off the map")?; }
    h.all(&m.procs.running)?;
    // (Body nodes, then the three drives felt as moods, under the last numbers before "none".)
    must(m.glance_body.iter().all(|b| (h.node(b.0) || (u32::MAX - 3..u32::MAX).contains(&b.0)) && amount(b.1)), "a need it can't have felt")?;
    must(rising(&m.glance_body, |b| b.0), "a list of nodes out of order")?;
    m.cont.iter().try_for_each(|a| h.action(a))
}

/// Its last think, which the next one reads.
fn report(r: &Report, h: &Held) -> Sound {
    h.all(r.ws.iter().chain(&r.learnt).chain(&r.option))?;
    for p in &r.percepts { h.percept(p)?; }
    h.amounts(&r.inject)?;
    must(r.scores.iter().all(|s| h.node(s.0)), "a node that isn't there")?;
    for x in &r.hops {
        h.amounts(&x.frontier)?;
        must(x.flows.iter().all(|f| h.node(f.0) && h.node(f.1)), "a node that isn't there")?;
    }
    for &(p, k, _) in &r.absent { h.place(p)?; h.kind(k)?; }
    must(total(r.backlog) && total(r.consolidated), "a total past its range")?;
    r.action.iter().try_for_each(|a| h.action(a))
}

/// What a layer around the mind keeps in it and saves beside it (`Ck for Mind` skips these): its
/// notes of empty places, what it expects of its ground, and what its senses can judge. A layer
/// that saves any of them calls this once they are read.
pub fn beside(m: &Mind<Runtime>, now: u32) -> Sound {
    let h = Held::of(m, now);
    for &(k, x, y) in &m.found_empty { h.kind(k)?; must(spot(x, y), "an empty place off the map")?; }
    let n = m.found_empty.len();
    must(m.empty_at.len() <= n && m.empty_w.len() <= n, "notes of empty places that disagree in number")?;
    for &(t, _) in &m.empty_at { h.past(t)?; }
    must(m.empty_w.iter().all(|&w| w <= 1000), "a note of an empty place past its range")?;
    h.past(m.fade_now)?;
    must(m.fade_kind.len() <= h.kinds, "a mind that doesn't fit the kinds of thing there are")?;
    must(m.nap_last.iter().all(|&x| amount(x)) && (0..=TOTAL).contains(&m.forage_rate), "a body's feeling past its range")?;
    must(amount(m.seeing.sight) && rising(&m.seeing.unclear, |i| *i), "what is in sight past its range")?;
    let c = &m.cfg;
    for v in [&c.relief_objs[..], &c.want_here[..], &c.felt_things[..]] { must(v.iter().all(|&n| h.node_or_none(n)), "a node that isn't there")?; }
    Ok(())
}

// ------------------------------------------------------------------ a person

/// What the people layer holds of its own mind: its node for each other person, with the trust it
/// writes there, its words for places, and what it was told.
pub(crate) fn person(p: &crate::people::person::Person, now: u32) -> Sound {
    let h = Held::of(&p.m, now);
    let trusts = |n: u32| h.node(n) && p.m.store.find(n, p.ids.truth, lt::ASSOC).is_some();
    must(p.pnode.iter().enumerate().all(|(j, &n)| if j == p.i { h.node_or_none(n) } else { trusts(n) }), "a person it can't think of")?;
    must(p.i < p.pnode.len() && p.rel.len() == p.pnode.len() && p.seen_d.len() == p.pnode.len(), "people that disagree in number")?;
    must(p.lex.iter().all(|l| p.m.store.ov.anchor(l.1).is_some()), "a word for a place that is nowhere")?;
    for t in &p.told { h.all([&t.thing])?; h.place(t.place)?; h.past(t.at)?; must(spot(t.est.0, t.est.1) && amount(t.tol), "a place told of off the map")?; }
    for n in &p.notes { h.all([&n.1])?; h.past(n.2)?; }
    // (Where it last saw each of the others: -1 for nowhere.)
    if let Some(s5) = &p.s5 {
        must(s5.models.len() == p.pnode.len(), "people that disagree in number")?;
        for (_, m) in s5.models.held() { if let Ok(pi) = usize::try_from(m.place) { h.place(pi)?; } }
    }
    Ok(())
}
/// A villager just read, whose mind's own clock stands at `now`. (The mind and the person were checked
/// as they were read, before that clock was: this holds their memories against it.)
pub(crate) fn villager(p: &crate::people::person::Person, now: u32) -> Sound { mind(&p.m, now)?; person(p, now)?; beside(&p.m, now) }
