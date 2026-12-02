//! Habits S1 (decision 12.4, the owner): **every habit translates automatically into English
//! statements**, one for each part of its description, literally: what it listens to, what it
//! keeps, each thing it does when told something, what it brings to mind, what it expects and what
//! it lets fade. It works on any description (odd ones a merge might make included): forms it has
//! no special words for are said plainly, never left out.
//!
//! The words come from the description alone, with one inference: a slot's verb ("ate", "saw
//! them") is read from the condition under which the habit writes to it, so "the place where I
//! last ate" says what `(near ate place 20 1)` means.

use super::lang::*;

/// Where an expression is read: in what the habit is told (`place` is where it happened), or when
/// it is asked (`place` is here).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ctx { Told, Asked }

fn field(f: F, c: Ctx) -> &'static str {
    match f {
        F::Tick => "the time", F::Day => "the day", F::Tod => "the time of day", F::Who => "them",
        F::Place => if c == Ctx::Asked { "here" } else { "the place" },
        F::X => "my x", F::Y => "my y", F::Act => "what I did", F::Val => "how it went", F::What => "the thing", F::To => "whom it was for",
        F::Want => "what I wanted to know", F::Cost => "what it cost", F::Given => "what I knew", F::From => "the kind of record", F::Next => "the next place", F::Goal => "where I was going",
        F::Kind => "the kind of record",
    }
}
fn ty_noun(t: Ty) -> &'static str { match t { Ty::Place => "place", Ty::Entity => "person", Ty::Tick => "time", Ty::Tod => "time of day", Ty::Day => "day", Ty::Act => "action", Ty::Feel => "feeling", Ty::Node => "thing", Ty::Kind => "kind", Ty::Coord => "position", Ty::Field => "question", Ty::Int => "number" } }
fn plural(n: &str) -> String { match n { "person" => "people".into(), "time of day" => "times of day".into(), _ if n.ends_with('y') && !n.ends_with("ay") => format!("{}ies", &n[..n.len() - 1]), _ => format!("{n}s") } }
fn q(s: &str) -> String { format!("\u{201c}{s}\u{201d}") }
fn fraction(sh: u8) -> String { match sh { 1 => "a half".into(), 2 => "a quarter".into(), 3 => "an eighth".into(), 4 => "a sixteenth".into(), 5 => "a thirty-second".into(), n => format!("1/{}", 1u64 << n) } }

/// The event a condition stands for, if it is one ("I eat", "I see someone"), with its past ("ate").
/// (Habits S3) a part of the day may qualify it: `(and (and (= kind did) (= act eat)) (= tod 1))`
/// is "I eat in the morning", past "ate in the morning".
fn event(e: &E) -> Option<(String, String)> {
    // (Review finding 7) the field and the constant may be written either way round, and the
    // parts of an `and` in any order.
    let is = |x: &E, f: F| -> Option<i32> { if let E::Op(Op::Eq, a, b) = x { match (&**a, &**b) { (E::F(g), E::C(k)) | (E::C(k), E::F(g)) if *g == f => return Some(*k), _ => {} } } None };
    // The leaves of an `and` tree: each must be a kind, an act or a part of the day.
    fn leaves<'a>(e: &'a E, out: &mut Vec<&'a E>) { if let E::Op(Op::And, a, b) = e { leaves(a, out); leaves(b, out); } else { out.push(e); } }
    let mut ls = vec![]; leaves(e, &mut ls);
    let (mut k, mut ac, mut tod) = (None, None, None);
    for l in ls { if let Some(v) = is(l, F::Kind) { if k.replace(v).is_some() { return None; } } else if let Some(v) = is(l, F::Act) { if ac.replace(v).is_some() { return None; } } else if let Some(v) = is(l, F::Tod) { if tod.replace(v).is_some() { return None; } } else { return None; } }
    let k = k?;
    let (now, past): (&str, &str) = match (k, ac) {
        (kind::DID, Some(act::EAT)) => ("I eat", "ate"), (kind::DID, Some(act::DRINK)) => ("I drink", "drank"), (kind::DID, Some(act::SLEEP)) => ("I sleep", "slept"),
        (kind::DID, Some(act::WARM)) => ("I warm up", "warmed up"), (kind::DID, Some(act::MEET)) => ("I find company", "found company"), (kind::DID, Some(act::WASH)) => ("I get clean", "got clean"),
        (kind::DID, _) => ("I do something", "did it"),
        (_, Some(_)) => return None,
        (kind::SEEN, None) => ("I see someone", "saw them"), (kind::TOLD, None) => ("someone tells something", "was told"), (kind::SURPRISE, None) => ("something surprises me", "was surprised"),
        (kind::ASKED, None) => ("I wonder about something", "wondered"), (kind::MOVED, None) => ("I walk from one place to the next", "walked"), _ => return None,
    };
    let when = match tod { None => String::new(), Some(t) => format!(" {}", tod_phrase(t)) };
    Some((format!("{now}{when}"), format!("{past}{when}")))
}
/// A part of the day as a phrase ("in the morning", "at midday", "after dark").
pub fn tod_phrase(t: i32) -> String {
    match t { 0 => "at dawn".into(), 1 => "in the morning".into(), 2 => "around midday".into(), 3 => "in the afternoon".into(), 4 => "in the evening".into(), 5 => "after dark".into(), x => format!("at time of day {x}") }
}

/// The verb of each slot: the event under which the habit writes to it (`None` if it is written
/// under no recognisable event, or several).
fn slot_verbs(d: &Desc) -> Vec<Option<String>> {
    let mut v: Vec<Option<Option<String>>> = vec![None; d.slots.len()];
    fn walk(s: &S, ev: Option<String>, v: &mut Vec<Option<Option<String>>>) {
        match s {
            S::If(c, b) => { let e = event(c).map(|x| x.1).or(ev); for x in b { walk(x, e.clone(), v); } }
            S::Put(i, ..) | S::Push(i) => { let i = *i as usize; if i < v.len() { v[i] = Some(match v[i].take() { None => ev, Some(p) if p == ev => p, _ => None }); } }
            _ => {}
        }
    }
    for s in &d.observe { walk(s, None, &mut v); }
    v.into_iter().map(|x| x.flatten()).collect()
}

/// For each slot, the record fields it is keyed by and the field it holds, when the habit writes
/// to it with plain fields (`(put next (goal place) next 1)`: keyed by goal and place, holding next).
fn slot_fields(d: &Desc) -> Vec<Option<(Vec<F>, Option<F>)>> {
    let mut v: Vec<Option<(Vec<F>, Option<F>)>> = vec![None; d.slots.len()];
    fn walk(s: &S, v: &mut Vec<Option<(Vec<F>, Option<F>)>>) {
        match s {
            S::If(_, b) => { for x in b { walk(x, v); } }
            S::Put(i, k, val, _) => {
                let i = *i as usize;
                if i < v.len() && v[i].is_none() {
                    let ks: Option<Vec<F>> = k.iter().map(|e| if let E::F(f) = e { Some(*f) } else { None }).collect();
                    if let Some(ks) = ks { v[i] = Some((ks, if let E::F(f) = val { Some(*f) } else { None })); }
                }
            }
            _ => {}
        }
    }
    for s in &d.observe { walk(s, &mut v); }
    v
}

struct W<'a> { d: &'a Desc, verbs: Vec<Option<String>> }
impl W<'_> {
    fn slot(&self, i: u8) -> String { self.d.slots.get(i as usize).map_or(format!("slot {i}"), |s| q(&s.name)) }
    fn e(&self, e: &E, c: Ctx) -> String {
        match e {
            E::C(x) if *x == NONE => "nothing".into(),
            E::C(x) => format!("{x}"),
            E::F(f) => field(*f, c).into(),
            E::It => "the place reached so far".into(),
            E::Op(Op::Div, a, b) => format!("{} in steps of {}", self.e(a, c), self.e(b, c)),
            E::Op(Op::Mod, a, b) => format!("{} in a cycle of {}", self.e(a, c), self.e(b, c)),
            E::Op(Op::Sub, a, b) => format!("{} less {}", self.e(a, c), self.e(b, c)),
            E::Op(Op::Add, a, b) => format!("{} plus {}", self.e(a, c), self.e(b, c)),
            E::Op(Op::Mul, a, b) => format!("{} times {}", self.e(a, c), self.e(b, c)),
            E::Op(Op::Min, a, b) => format!("the smaller of {} and {}", self.e(a, c), self.e(b, c)),
            E::Op(Op::Max, a, b) => format!("the larger of {} and {}", self.e(a, c), self.e(b, c)),
            E::Op(..) => self.cond(e, c),
            E::If(x, a, b) => format!("{} if {}, else {}", self.e(a, c), self.cond(x, c), self.e(b, c)),
            E::Get(i, k, rd) => {
                let s = self.slot(*i);
                let key = self.key(k, c);
                let of = if key.is_empty() { String::new() } else { format!(" for {key}") };
                match rd { Rd::Top(0) => format!("what {s} holds first{of}"), Rd::Top(n) => format!("what {s} holds in place {}{of}", n + 1), Rd::W(n) => format!("the weight of choice {} in {s}{of}", n + 1),
                    Rd::Count => format!("the total in {s}{of}"), Rd::At => format!("when {s} was last noted{of}"), Rd::Has => format!("whether {s} holds anything{of}") }
            }
            E::Sub(u, v, qq, n) => if *n == 0 { format!("{}{}", self.sub(*u, v).replacen(" gives", " gives first", 1), self.about(qq, c)) } else { format!("{}{} (its choice {})", self.sub(*u, v), self.about(qq, c), n + 1) },
            E::Dist(a, b) => format!("the distance from {} to {}", self.e(a, c), self.e(b, c)),
            E::Walk(a, b) => format!("how long a walk it is from {} to {}", self.e(a, c), self.e(b, c)),
            E::Since(a) => format!("how long ago {} was", self.e(a, c)),
        }
    }
    fn sub(&self, u: u8, v: &str) -> String { let n = self.d.uses.get(u as usize).map_or(format!("habit {u}"), |s| q(s)); if v.is_empty() { format!("what my {n} habit gives") } else { format!("what my {n} habit gives as {}", q(v)) } }
    fn about(&self, qq: &[(F, E)], c: Ctx) -> String {
        if qq.is_empty() { return String::new(); }
        let parts: Vec<String> = qq.iter().map(|(f, e)| { let v = self.e(e, c); if v == field(*f, c) { v } else { format!("{} = {v}", field(*f, c)) } }).collect();
        format!(" for {}", parts.join(" and "))
    }
    fn key(&self, k: &[E], c: Ctx) -> String {
        let parts: Vec<String> = k.iter().map(|e| match e { E::F(F::Who) => "that person".into(), _ => self.e(e, c) }).collect();
        parts.join(" and ")
    }
    fn cond(&self, e: &E, c: Ctx) -> String {
        if let Some((now, _)) = event(e) { return now; }
        match e {
            E::Op(Op::And, a, b) => format!("{} and {}", self.cond(a, c), self.cond(b, c)),
            E::Op(Op::Or, a, b) => format!("{} or {}", self.cond(a, c), self.cond(b, c)),
            // "I noted it less than 60 ticks ago"
            E::Op(Op::Lt, a, b) => {
                if let (E::Op(Op::Sub, t, g), E::C(n)) = (&**a, &**b) { if let (E::F(F::Tick), E::Get(i, k, Rd::At)) = (&**t, &**g) {
                    let key = self.key(k, c);
                    let what = match self.verbs.get(*i as usize).cloned().flatten() { Some(v) => format!("I last {v}"), None => format!("{} was last noted{}", self.slot(*i), if key.is_empty() { String::new() } else { format!(" for {key}") }) };
                    return format!("{what} less than {n} ticks ago");
                } }
                // (Habits S3, felt units) "I last saw them less than a few hours ago".
                if let (E::Since(g), E::C(n)) = (&**a, &**b) { if let E::Get(i, k, Rd::At) = &**g {
                    let key = self.key(k, c);
                    let what = match self.verbs.get(*i as usize).cloned().flatten() { Some(v) => format!("I last {v}"), None => format!("{} was last noted{}", self.slot(*i), if key.is_empty() { String::new() } else { format!(" for {key}") }) };
                    return format!("{what} less than {} ago", felt::span_words(*n));
                } }
                if let (E::C(n), E::Dist(x, y)) = (&**a, &**b) { return format!("{} is more than {n} cells from {}", self.e(y, c), self.e(x, c)); }
                if let (E::C(n), E::Walk(x, y)) = (&**a, &**b) { return format!("{} is more than {} from {}", self.e(y, c), felt::walk_words(*n), self.e(x, c)); }
                if let (E::Walk(x, y), E::C(n)) = (&**a, &**b) { return format!("{} is less than {} from {}", self.e(y, c), felt::walk_words(*n), self.e(x, c)); }
                format!("{} is less than {}", self.e(a, c), self.e(b, c))
            }
            E::Op(Op::Le, a, b) => format!("{} is at most {}", self.e(a, c), self.e(b, c)),
            E::Op(op @ (Op::Eq | Op::Ne), a, b) => {
                let not = if *op == Op::Ne { " not" } else { "" };
                // (Review finding 7) a constant compared with the kind of record or what I did is named.
                let named = |f: &E, k: &E| -> Option<String> { match (f, k) {
                    (E::F(F::Kind), E::C(v)) => kind::NAMES.get(*v as usize).filter(|_| *v > 0).map(|n| format!("the record is{not} a {n} one")),
                    (E::F(F::Act), E::C(v)) => act::NAMES.get(*v as usize).filter(|_| *v > 0).map(|n| format!("what I did is{not} to {n}")),
                    (E::F(F::Who), E::C(v)) if *v != NONE => Some(format!("it is{not} about person {v}")),
                    (E::F(F::Tod), E::C(v)) if (0..6).contains(v) => Some(format!("it is{not} {}", TOD_WORDS[*v as usize])),
                    _ => None } };
                named(a, b).or_else(|| named(b, a)).unwrap_or_else(|| format!("{} is{not} {}", self.e(a, c), self.e(b, c)))
            }
            _ => format!("{} is not zero", self.e(e, c)),
        }
    }
    fn stmt(&self, s: &S, top: bool) -> String {
        match s {
            S::If(c, b) => {
                let body: Vec<String> = b.iter().map(|x| self.stmt(x, false)).collect();
                let lead = if top && event(c).is_some() { "whenever" } else { "if" };
                format!("{lead} {}, {}", self.cond(c, Ctx::Told), body.join("; and "))
            }
            S::Put(i, k, v, w) => {
                let slot = &self.d.slots[*i as usize];
                let key = self.key(k, Ctx::Told);
                let under = if key.is_empty() { String::new() } else { format!(" against {key}") };
                let val = self.e(v, Ctx::Told);
                let wt = self.e(w, Ctx::Told);
                match slot.cell {
                    Cell::Last => format!("I note {val}{under} in {}", self.slot(*i)),
                    Cell::Votes(_) => if wt == "1" { format!("I count {val} once more{under} in {}", self.slot(*i)) } else { format!("I add {wt} to {val}{under} in {}", self.slot(*i)) },
                    Cell::Count => format!("I add {wt} to the total{under} in {}", self.slot(*i)),
                    Cell::Hist(_) => format!("I add {wt} to the bin of {val}{under} in {}", self.slot(*i)),
                    Cell::Ring(_) => format!("I keep the whole record in {}", self.slot(*i)),
                }
            }
            S::Push(i) => format!("I keep the whole record in {}", self.slot(*i)),
            S::Fade(i, sh) => format!("everything in {} fades by {}", self.slot(*i), fraction(*sh)),
            S::Drop(i, k, v) => format!("I forget {}{} in {}", self.e(v, Ctx::Told), { let key = self.key(k, Ctx::Told); if key.is_empty() { String::new() } else { format!(" against {key}") } }, self.slot(*i)),
        }
    }
    /// An answer, as a noun phrase ("the place within 20 cells of here where I last ate").
    fn ans(&self, a: &A) -> String {
        let c = Ctx::Asked;
        match a {
            A::Top(i, k, n) => {
                let s = &self.d.slots[*i as usize];
                let key = self.key(k, c);
                let verb = self.verbs.get(*i as usize).cloned().flatten();
                let noun = ty_noun(s.val);
                let many = if *n == 1 { format!("the {noun}") } else { format!("the {n} {}", plural(noun)) };
                let of = if key.is_empty() { String::new() } else { format!(" for {key}") };
                if let (Some((fs, val)), true) = (slot_fields(self.d).get(*i as usize).cloned().flatten(), k.len() > 1) {
                    let noun = match val { Some(F::Next) => "next place".to_string(), Some(f) => field(f, Ctx::Told).trim_start_matches("the ").to_string(), None => noun.to_string() };
                    let many = if *n == 1 { format!("the {noun}") } else { format!("the {n} {}", plural(&noun)) };
                    let how = match (s.cell, verb) { (Cell::Last, Some(v)) => format!(" I last {v} to"), (Cell::Votes(_), Some(v)) => format!(" I most often {v} to"), _ => String::new() };
                    let parts: Vec<String> = fs.iter().zip(k).map(|(f, e)| { let x = self.e(e, c); match f { F::Goal => format!("on the way to {x}"), F::Place => format!("from {x}"), F::Who => format!("for {x}"), F::Tod => format!("at {x}"), _ => format!("with {} {x}", field(*f, Ctx::Told)) } }).collect();
                    return format!("{many}{how}, {}", parts.join(", "));
                }
                match (s.cell, verb) {
                    (Cell::Last, Some(v)) if s.val == Ty::Place => format!("where I last {v}{}", if key.is_empty() || key == "that person" { String::new() } else { format!(" ({key})") }),
                    (Cell::Votes(_), Some(v)) if s.val == Ty::Place => format!("{many} where I most often {v}{}", if key.is_empty() || key == "that person" { String::new() } else { format!(" ({key})") }),
                    (Cell::Last, _) => format!("the last {noun} noted in {}{of}", self.slot(*i)),
                    (Cell::Votes(_), _) | (Cell::Hist(_), _) => format!("{many} noted most in {}{of}", self.slot(*i)),
                    (Cell::Count, _) => format!("the total in {}{of}", self.slot(*i)),
                    (Cell::Ring(_), _) => format!("what {} holds", self.slot(*i)),
                }
            }
            A::Val(e) => self.e(e, c),
            A::First(v) => v.iter().map(|x| self.ans(x)).collect::<Vec<_>>().join("; if I know none, "),
            A::Blend(v) => format!("a blend of {}", v.iter().map(|(w, x)| format!("{} (weight {w})", self.ans(x))).collect::<Vec<_>>().join(" and ")),
            A::If(x, y, z) => format!("if {}, {}; otherwise {}", self.cond(x, c), self.ans(y), self.ans(z)),
            A::Chain(i, _, s, n) => format!("where I get to from {} following {} forward {} times", self.e(s, c), self.slot(*i), self.e(n, c)),
            A::Path(i, a, b, n, av) => format!("the first step of the shortest way from {} to {} over my map {} (at most {n} steps{})", self.e(a, c), self.e(b, c), self.slot(*i), av.map_or(String::new(), |(j, t)| format!(", keeping away from places where {} is {t} or more", self.slot(j)))),
            A::Sub(u, v, qq) => format!("{}{}", self.sub(*u, v), self.about(qq, c)),
            A::Make(..) => "a new habit, built from the questions I keep asking and what I have seen".into(),
            A::Near(i, ce, r, n) | A::NearWalk(i, ce, r, n) => {
                let s = &self.d.slots[*i as usize];
                let many = if *n == 1 { "the place".to_string() } else { format!("the {n} places") };
                let which = match (s.cell, self.verbs.get(*i as usize).cloned().flatten()) {
                    (Cell::Last, Some(v)) if s.val == Ty::Tick => format!("where I last {v}"),
                    (Cell::Last, _) => format!("with the latest {}", self.slot(*i)),
                    (_, Some(v)) => format!("where I {v} most"),
                    _ => format!("with the most in {}", self.slot(*i)),
                };
                let within = if matches!(a, A::NearWalk(..)) { felt::walk_words(*r) } else { format!("{r} cells") };
                format!("{many} within {within} of {} {which}", self.e(ce, c))
            }
        }
    }
}

fn concept_words(c: &str) -> String {
    match c { "hunger" => "I'm hungry".into(), "thirst" => "I'm thirsty".into(), "fatigue" => "I'm tired".into(), "pain" => "I'm in pain".into(), "danger" => "I sense danger".into(),
        "cold" => "I'm cold".into(), "lonely" => "I'm lonely".into(), "dirty" => "I'm dirty".into(),
        "dawn" | "morning" | "midday" | "afternoon" | "evening" => format!("it's {c}"), "night" => "it's dark".into(), x => format!("{} is on my mind", if x.starts_with("a ") { x.to_string() } else { x.to_string() }) }
}

fn memory(d: &Desc, w: &W, s: &Slot, i: usize) -> String {
    let keys: Vec<&str> = s.key.iter().map(|t| ty_noun(*t)).collect();
    let each = if keys.is_empty() { String::new() } else { format!("for each {}, ", keys.join(" and ")) };
    let verb = w.verbs.get(i).cloned().flatten();
    let holds = match (s.cell, verb) {
        (Cell::Last, Some(v)) if s.val == Ty::Tick => format!("when I last {v} there"),
        (Cell::Last, Some(v)) if s.val == Ty::Place => format!("the place where I last {v}, and when"),
        (Cell::Votes(k), Some(v)) if s.val == Ty::Place && s.key.len() <= 1 => format!("the {k} {} where I {v} most often", plural(ty_noun(s.val))),
        (Cell::Last, _) => format!("the last {} noted, and when", ty_noun(s.val)),
        (Cell::Votes(k), _) => format!("the {k} {} noted most", plural(ty_noun(s.val))),
        (Cell::Count, _) => "a running total".into(),
        (Cell::Hist(n), _) => format!("how often each of {n} {} comes up", plural(ty_noun(s.val))),
        (Cell::Ring(n), _) => format!("the last {n} records, whole"),
    };
    let cap = if s.key.is_empty() || matches!(s.cell, Cell::Ring(_)) { String::new() } else if keys.len() == 1 { format!(" (up to {} {})", s.cap, plural(keys[0])) } else { format!(" (up to {} entries)", s.cap) };
    let _ = d;
    format!("I remember {}: {each}{holds}{cap}.", q(&s.name))
}

/// The statements, in order. The first says when the habit fires (or that it only answers).
pub fn statements(d: &Desc) -> Vec<String> {
    let w = W { d, verbs: slot_verbs(d) };
    let mut out = vec![];
    let cap = |s: String| { let mut c = s.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) };
    match &d.node {
        Some(n) if !n.inputs.is_empty() => {
            let parts: Vec<String> = n.inputs.iter().map(|i| match i { In::Concept(c) => concept_words(c), In::Someone => "someone is on my mind and out of sight".into(), In::Here => "I'm at a place I know".into() }).collect();
            out.push(format!("When {}:", parts.join(if n.all { " and " } else { " or " })));
        }
        _ => out.push("When another habit asks me (I never fire on my own):".into()),
    }
    if !d.uses.is_empty() { out.push(format!("I can ask my habits {}.", d.uses.iter().map(|u| q(u)).collect::<Vec<_>>().join(" and "))); }
    for (i, s) in d.slots.iter().enumerate() { out.push(memory(d, &w, s, i)); }
    for s in &d.observe { out.push(format!("{}.", cap(w.stmt(s, true)))); }
    let pushes = d.node.as_ref().map(|n| n.push.clone()).unwrap_or_default();
    if pushes.is_empty() || !pushes.iter().any(|p| p.view.is_empty()) { out.push(format!("Asked, I give {}.", w.ans(&d.ask))); }
    for (n, a) in &d.views { if !pushes.iter().any(|p| &p.view == n) { out.push(format!("Asked for {}, I give {}.", q(n), w.ans(a))); } }
    for p in &pushes {
        let a = if p.view.is_empty() { &d.ask } else { &d.views.iter().find(|v| v.0 == p.view).unwrap().1 };
        let strong = format!("(as strongly as {} at most)", p.gain);
        match a {
            A::If(c, x, y) if matches!(&**y, A::Val(E::C(v)) if *v == NONE) => out.push(format!("Then, if {}, I think of {} {strong}; otherwise of nothing.", w.cond(c, Ctx::Asked), w.ans(x))),
            A::If(c, x, y) => out.push(format!("Then, if {}, I think of {} {strong}; otherwise of {}.", w.cond(c, Ctx::Asked), w.ans(x), w.ans(y))),
            _ => out.push(format!("Then I think of {} {strong}.", w.ans(a))),
        }
    }
    if let Some(x) = d.node.as_ref().and_then(|n| n.expect.as_ref()) {
        let what = match (x.kind, x.act) { (kind::DID, act::EAT) => "to eat", (kind::DID, act::DRINK) => "to drink", (kind::DID, act::SLEEP) => "to sleep", (kind::DID, act::WARM) => "to warm up", (kind::DID, act::MEET) => "to find company", (kind::DID, act::WASH) => "to get clean", (kind::SEEN, _) => "to see them", (kind::MOVED, _) => "to walk on from", _ => "something to happen" };
        let at = if x.at.is_empty() { "there".to_string() } else { let a = &d.views.iter().find(|v| v.0 == x.at).unwrap().1; format!("at {}", w.ans(a)) };
        let within = if x.felt { felt::span_words(x.within).to_string() } else { format!("{} ticks", x.within) };
        out.push(format!("I expect {what} {at} within {within}. If I get there and it doesn't happen, I'm surprised, and this habit weakens."));
        // Stage C (12.10): what the habit amounts to, as the person's own belief.
        if let (Some(n), Some(p)) = (d.node.as_ref().filter(|n| !n.inputs.is_empty()), pushes.first()) {
            let a = if p.view.is_empty() { &d.ask } else { &d.views.iter().find(|v| v.0 == p.view).unwrap().1 };
            let cond: Vec<String> = n.inputs.iter().map(input_words).collect();
            let when = cond.join(if n.all { " and " } else { " or " });
            let v = belief_verb(x.kind, x.act);
            // (Review C, L3: a decision in the answer stays in the belief.)
            out.push(match a {
                A::If(c, y, z) if matches!(&**z, A::Val(E::C(k)) if *k == NONE) => format!("So I believe that when {when}, if {}, {} {v}.", w.cond(c, Ctx::Asked), w.ans(y)),
                A::If(c, y, z) => format!("So I believe that when {when}, if {}, {} {v}; otherwise {} {v}.", w.cond(c, Ctx::Asked), w.ans(y), w.ans(z)),
                a => format!("So I believe that when {when}, {} {v}.", w.ans(a)),
            });
        }
    }
    for s in &d.forget { out.push(format!("Each night, {}.", w.stmt(s, false))); }
    out
}

/// What a place is believed to do, by the kind of thing a habit expects there (stage C, 12.10).
pub fn belief_verb(k: i32, a: i32) -> &'static str {
    match (k, a) { (kind::DID, act::EAT) => "will feed me", (kind::DID, act::DRINK) => "will give me water", (kind::DID, act::SLEEP) => "is where I'll sleep", (kind::DID, act::WARM) => "will warm me",
        (kind::DID, act::MEET) => "is where I'll find company", (kind::DID, act::WASH) => "will get me clean", (kind::SEEN, _) => "is where I'll find them", _ => "is where it will happen" }
}

/// A condition in words (`asked`: in an answer, where `place` is here; else in what it is told).
pub fn cond_words(d: &Desc, e: &E, asked: bool) -> String { W { d, verbs: slot_verbs(d) }.cond(e, if asked { Ctx::Asked } else { Ctx::Told }) }
/// An answer in words.
pub fn answer_words(d: &Desc, a: &A) -> String { W { d, verbs: slot_verbs(d) }.ans(a) }
/// A statement in words.
pub fn stmt_words(d: &Desc, s: &S) -> String { W { d, verbs: slot_verbs(d) }.stmt(s, false) }
/// An expression in words.
pub fn expr_words(d: &Desc, e: &E, asked: bool) -> String { W { d, verbs: slot_verbs(d) }.e(e, if asked { Ctx::Asked } else { Ctx::Told }) }
/// One slot's line of memory.
pub fn memory_words(d: &Desc, i: usize) -> String { let w = W { d, verbs: slot_verbs(d) }; memory(d, &w, &d.slots[i], i) }
/// An input in words.
pub fn input_words(i: &In) -> String { match i { In::Concept(c) => concept_words(c), In::Someone => "someone is on my mind and out of sight".into(), In::Here => "I'm at a place I know".into() } }
