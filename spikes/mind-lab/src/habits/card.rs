//! Habits S1 (decision 12.4, the owner): **a standard UI component per habit.** Any description,
//! odd merged ones included, is shown in one layout, so a reader inspects every habit the same
//! way:
//! - **inputs**: the nodes it listens to, and whether all or any of them;
//! - **memory**: its slots, what each keeps and how much (and, from a run, how full they are);
//! - **decisions**: each `if` (and each back-off) as a branch, with both ways shown;
//! - **outputs**: which nodes it pushes and how hard, and what it predicts;
//! - **strength** and its record of predictions kept and broken (from a run);
//! - **worst-case cost**, worked out from the description, and which brain may reach it;
//! - the English statements, and the description itself.
//!
//! `card` is one self-contained `<section>`; `page` wraps cards with the stylesheet (light and
//! dark). Nothing here reads anything but the description and the numbers it is given.

use super::cost::{self, Ceilings};
use super::english;
use super::lang::*;
use std::fmt::Write;

/// What a run says about one habit (all optional: a card works from the description alone).
#[derive(Clone, Debug, Default)]
pub struct Live {
    /// Minds that hold it, and its strength in each at the end (0..1000).
    pub strengths: Vec<i32>,
    pub fired: u64, pub pushed: u64, pub followed: u64, pub overridden: u64, pub refused: u64,
    /// (Review finding 1) pushes to somewhere other than where the mind is, and of those, the
    /// times the mind went there; and the same share in a shadow run (pushes worked out but not
    /// given), the baseline the uplift is measured against.
    pub pushed_away: u64, pub followed_away: u64, pub base_away: Option<f64>,
    pub kept: u64, pub broken: u64, pub lapsed: u64,
    /// Fuel spent asking it, per firing; and told records, per mind-day.
    pub fuel_per_fire: f64, pub observe_fuel: u64, pub asks: u64,
    /// Per slot: mean entries and bytes per mind at the end.
    pub slots: Vec<(f64, f64)>,
    /// Questions it answered instead of thinking them through (where-habits).
    pub answered: u64,
    /// Dormant at the end, revived.
    pub dormant: usize, pub revived: u64,
    /// A line of context ("200 valleys × 30 days").
    pub note: String,
    /// Stage C (12.10): what this person believes, with its own place names, and whether it is
    /// true by the world's truth (which no mind reads). Empty: not shown.
    pub belief: String, pub truth: String,
}

/// A count with thousands separated (12,345).
fn th(n: u64) -> String { let d = n.to_string(); let mut o = String::new(); for (k, c) in d.chars().enumerate() { if k > 0 && (d.len() - k) % 3 == 0 { o.push(','); } o.push(c); } o }

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

/// A decision found in a description: where it is, the condition, and the two ways.
pub struct Decision { pub part: &'static str, pub cond: String, pub then: String, pub otherwise: String }

/// Every decision, in reading order: every `if` (in a statement, an expression anywhere, a key,
/// a value, an answer) and every back-off. (Review finding 7: the first version missed `if`s
/// inside values, keys and answers' keys.)
pub fn decisions(d: &Desc) -> Vec<Decision> {
    let mut out = vec![];
    fn ex(d: &Desc, e: &E, part: &'static str, asked: bool, out: &mut Vec<Decision>) {
        match e {
            E::If(c, a, b) => { out.push(Decision { part, cond: english::cond_words(d, c, asked), then: english::expr_words(d, a, asked), otherwise: english::expr_words(d, b, asked) }); ex(d, c, part, asked, out); ex(d, a, part, asked, out); ex(d, b, part, asked, out); }
            E::Op(_, a, b) | E::Dist(a, b) | E::Walk(a, b) => { ex(d, a, part, asked, out); ex(d, b, part, asked, out); }
            E::Since(a) => ex(d, a, part, asked, out),
            E::Get(_, k, _) => { for x in k { ex(d, x, part, asked, out); } }
            E::Sub(_, _, q, _) => { for (_, x) in q { ex(d, x, part, asked, out); } }
            _ => {}
        }
    }
    fn st(d: &Desc, s: &S, part: &'static str, out: &mut Vec<Decision>) {
        match s {
            S::If(c, b) => {
                let then: Vec<String> = b.iter().filter(|x| !matches!(x, S::If(..))).map(|x| english::stmt_words(d, x)).collect();
                let nested = b.iter().any(|x| matches!(x, S::If(..)));
                out.push(Decision { part, cond: english::cond_words(d, c, false), then: if then.is_empty() { "(the decisions below)".into() } else { then.join("; ") + if nested { "; and the decisions below" } else { "" } }, otherwise: "do nothing".into() });
                ex(d, c, part, false, out);
                for x in b { st(d, x, part, out); }
            }
            S::Put(_, k, v, w) => { for x in k { ex(d, x, part, false, out); } ex(d, v, part, false, out); ex(d, w, part, false, out); }
            S::Drop(_, k, v) => { for x in k { ex(d, x, part, false, out); } ex(d, v, part, false, out); }
            _ => {}
        }
    }
    fn an(d: &Desc, a: &A, part: &'static str, out: &mut Vec<Decision>) {
        match a {
            A::If(c, x, y) => { out.push(Decision { part, cond: english::cond_words(d, c, true), then: english::answer_words(d, x), otherwise: english::answer_words(d, y) }); ex(d, c, part, true, out); an(d, x, part, out); an(d, y, part, out); }
            A::First(v) => {
                for k in 0..v.len().saturating_sub(1) {
                    out.push(Decision { part, cond: format!("I know {}", english::answer_words(d, &v[k])), then: "give it".to_string(), otherwise: format!("try {}", english::answer_words(d, &v[k + 1])) });
                }
                for x in v { an(d, x, part, out); }
            }
            A::Blend(v) => { for (_, x) in v { an(d, x, part, out); } }
            A::Val(e) => ex(d, e, part, true, out),
            A::Top(_, k, _) => { for x in k { ex(d, x, part, true, out); } }
            A::Chain(_, k, s, n) => { for x in k { ex(d, x, part, true, out); } ex(d, s, part, true, out); ex(d, n, part, true, out); }
            A::Path(_, a, b, _, _) => { ex(d, a, part, true, out); ex(d, b, part, true, out); }
            A::Near(_, c, _, _) | A::NearWalk(_, c, _, _) => ex(d, c, part, true, out),
            A::Sub(_, _, q) => { for (_, x) in q { ex(d, x, part, true, out); } }
            A::Make(..) => {}
        }
    }
    for s in &d.observe { st(d, s, "when told something", &mut out); }
    an(d, &d.ask, "when asked", &mut out);
    for (_, v) in &d.views { an(d, v, "in a view", &mut out); }
    for s in &d.forget { st(d, s, "each night", &mut out); }
    out
}

fn ty_target(t: Ty) -> &'static str { match t { Ty::Place => "a place node", Ty::Entity => "a person's node", Ty::Node => "a concept node", _ => "nothing (not a node)" } }

/// The card for one habit. `env` holds the habits it may ask (for its bound).
pub fn card(d: &Desc, env: &[&Desc], live: Option<&Live>) -> String {
    let mut o = String::new();
    let b = cost::bound(d, env);
    let c = Ceilings::default();
    let id = d.name.replace(|ch: char| !ch.is_ascii_alphanumeric(), "-");
    let _ = write!(o, "<section class=\"hcard\" id=\"h-{id}\">");
    let kind = if d.node.as_ref().is_some_and(|n| !n.inputs.is_empty()) { "habit node" } else if d.node.is_some() { "habit node (never fires itself)" } else { "helper habit (asked by others)" };
    let _ = write!(o, "<header><h2>{}</h2><span class=\"kind\">{kind}</span><span class=\"size\">{} bytes</span></header>", esc(&d.name), d.size());
    if let Some(l) = live.filter(|l| !l.belief.is_empty()) { let _ = write!(o, "<p class=\"belief\"><b>{}</b>{}</p>", esc(&l.belief), if l.truth.is_empty() { String::new() } else { format!(" <span class=\"hint\">({})</span>", esc(&l.truth)) }); }
    // English first: the plain statement of what it does.
    o.push_str("<ol class=\"english\">");
    for s in english::statements(d) { let _ = write!(o, "<li>{}</li>", esc(&s)); }
    o.push_str("</ol><div class=\"grid\">");
    // Inputs.
    o.push_str("<div class=\"part\"><h3>Inputs</h3>");
    match &d.node {
        Some(n) if !n.inputs.is_empty() => {
            let _ = write!(o, "<p class=\"hint\">Fires when {} {} active; how strongly is set by {}.</p><div class=\"chips\">", if n.all { "all of these are" } else { "any of these is" }, if n.inputs.len() == 1 { "" } else { "together" }, if n.all { "the weakest" } else { "the strongest" });
            for i in &n.inputs { let (t, w) = match i { In::Concept(c) => (c.clone(), english::input_words(i)), In::Someone => ("someone".into(), english::input_words(i)), In::Here => ("here".into(), english::input_words(i)) }; let _ = write!(o, "<span class=\"chip in\" title=\"{}\">{}</span>", esc(&w), esc(&t)); }
            o.push_str("</div>");
        }
        _ => o.push_str("<p class=\"hint\">None: it never fires on its own. Other habits ask it.</p>"),
    }
    if !d.uses.is_empty() { let _ = write!(o, "<p class=\"hint\">Asks: {}</p>", d.uses.iter().map(|u| format!("<a href=\"#h-{}\">{}</a>", u.replace(|ch: char| !ch.is_ascii_alphanumeric(), "-"), esc(u))).collect::<Vec<_>>().join(", ")); }
    o.push_str("</div>");
    // Memory.
    o.push_str("<div class=\"part\"><h3>Memory</h3>");
    if d.slots.is_empty() { o.push_str("<p class=\"hint\">Keeps nothing of its own.</p>"); } else {
        o.push_str("<table><tr><th>slot</th><th>keeps</th><th>cap</th>");
        if live.is_some_and(|l| !l.slots.is_empty()) { o.push_str("<th>held (mean)</th>"); }
        o.push_str("</tr>");
        for (i, s) in d.slots.iter().enumerate() {
            let keys: Vec<&str> = s.key.iter().map(|t| TY_NAMES[*t as usize]).collect();
            let words = english::memory_words(d, i);
            let words = words.split_once(": ").map_or(words.clone(), |x| x.1.trim_end_matches('.').to_string());
            let _ = write!(o, "<tr><td><code>{}</code></td><td>{}<br><span class=\"hint\">key ({}) → {} {}</span></td><td>{}</td>", esc(&s.name), esc(&words), keys.join(" "), cell_text(s.cell), TY_NAMES[s.val as usize], if s.key.is_empty() { 1 } else { s.cap as usize });
            if let Some(l) = live.filter(|l| !l.slots.is_empty()) { let (e, by) = l.slots.get(i).copied().unwrap_or((0.0, 0.0)); let _ = write!(o, "<td>{e:.1} entries, {by:.0} B</td>"); }
            o.push_str("</tr>");
        }
        o.push_str("</table>");
    }
    o.push_str("</div>");
    // Decisions.
    let ds = decisions(d);
    o.push_str("<div class=\"part wide\"><h3>Decisions</h3>");
    if ds.is_empty() { o.push_str("<p class=\"hint\">None: it does the same every time.</p>"); }
    for x in &ds {
        let _ = write!(o, "<div class=\"branch\"><div class=\"cond\"><span class=\"where\">{}</span> if {}</div><div class=\"ways\"><div class=\"yes\"><b>yes</b> → {}</div><div class=\"no\"><b>no</b> → {}</div></div></div>", x.part, esc(&x.cond), esc(&x.then), esc(&x.otherwise));
    }
    o.push_str("</div>");
    // Outputs.
    o.push_str("<div class=\"part\"><h3>Outputs</h3>");
    match &d.node {
        Some(n) if !n.push.is_empty() => {
            o.push_str("<p class=\"hint\">Pushes activation onto the mind's own nodes. The mind still chooses.</p>");
            for p in &n.push {
                let a = if p.view.is_empty() { &d.ask } else { &d.views.iter().find(|v| v.0 == p.view).unwrap().1 };
                let t = d.ty_answer(a);
                let _ = write!(o, "<div class=\"push\"><div>{} <span class=\"hint\">({}{})</span></div><div class=\"bar\"><span style=\"width:{}%\"></span></div><div class=\"hint\">up to {} × how strongly it fires × its strength</div></div>", esc(&english::answer_words(d, a)), ty_target(t), if p.view.is_empty() { String::new() } else { format!(", view {}", p.view) }, p.gain / 10, p.gain);
            }
            let _ = write!(o, "<p class=\"hint\">Also brings itself to mind: its own node, {}.</p>", esc(&format!("habit: {}", d.name)));
            if let Some(x) = &n.expect { let _ = write!(o, "<p><b>Predicts:</b> a <code>{}</code>{} record {} within {}.</p>", kind::NAMES.get(x.kind as usize).unwrap_or(&"?"), if x.act == NONE { String::new() } else { format!(" <code>{}</code>", act::NAMES.get(x.act as usize).unwrap_or(&"?")) }, if x.at.is_empty() { "at the place it pushed".to_string() } else { format!("at its <code>{}</code> place", esc(&x.at)) }, if x.felt { format!("{} ({} felt minutes)", felt::span_words(x.within), x.within) } else { format!("{} ticks", x.within) }); }
        }
        _ => { let _ = write!(o, "<p class=\"hint\">Pushes nothing itself. Asked, it gives {} ({}).</p>", esc(&english::answer_words(d, &d.ask)), ty_target(d.answer_ty())); }
    }
    o.push_str("</div>");
    // Strength and record.
    o.push_str("<div class=\"part\"><h3>Strength and record</h3>");
    match live {
        Some(l) if !l.strengths.is_empty() => {
            let mut s = l.strengths.clone(); s.sort_unstable();
            let mean = s.iter().map(|&x| x as f64).sum::<f64>() / s.len() as f64;
            let med = s[s.len() / 2];
            let _ = write!(o, "<div class=\"meter\"><span style=\"width:{:.0}%\"></span></div><p>mean strength <b>{mean:.0}</b> of 1000 (median {med}, range {}–{}) over {} minds{}.</p>", mean / 10.0, s[0], s[s.len() - 1], s.len(), if l.dormant > 0 { format!("; {} dormant", l.dormant) } else { String::new() });
            // A histogram of strengths in ten bins.
            let mut bins = [0usize; 10];
            for &x in &s { bins[(x.clamp(0, 999) / 100) as usize] += 1; }
            let mx = *bins.iter().max().unwrap_or(&1).max(&1);
            o.push_str("<div class=\"hist\" title=\"strength at the end, 0 to 1000, in tenths\">");
            for (k, &n) in bins.iter().enumerate() { let _ = write!(o, "<span style=\"height:{}%\" title=\"{}–{}: {n}\"></span>", n * 100 / mx, k * 100, k * 100 + 99); }
            o.push_str("</div>");
            let tested = l.kept + l.broken;
            let away = if l.pushed_away > 0 { l.followed_away as f64 / l.pushed_away as f64 } else { 0.0 };
            let uplift = match l.base_away { Some(b) => format!("<tr><td>… when the push is withheld (a shadow run)</td><td>{:.1}%</td></tr><tr><td><b>uplift from the push</b></td><td><b>{:+.1} points</b></td></tr>", 100.0 * b, 100.0 * (away - b)), None => String::new() };
            let _ = write!(o, "<table class=\"nums\"><tr><td>fired</td><td>{}</td></tr><tr><td>pushed a place</td><td>{}</td></tr><tr><td>… somewhere other than here</td><td>{}</td></tr><tr><td>… and the mind went there</td><td>{:.1}%</td></tr>{uplift}<tr><td>prediction accuracy (kept / broken)</td><td>{} / {}{}</td></tr><tr><td>untested (never got there)</td><td>{}</td></tr>{}<tr><td>out of reach (stress)</td><td>{}</td></tr></table><p class=\"hint\">Staying where the mind already is doesn't count as following: the push has to be somewhere else. Accuracy barely depends on the push.</p>",
                th(l.fired), th(l.pushed), th(l.pushed_away), 100.0 * away,
                th(l.kept), th(l.broken), if tested > 0 { format!(" ({:.0}%)", 100.0 * l.kept as f64 / tested as f64) } else { String::new() }, th(l.lapsed),
                if l.answered > 0 { format!("<tr><td>questions answered instead of thinking</td><td>{}</td></tr>", th(l.answered)) } else { String::new() }, th(l.refused));
        }
        _ => o.push_str("<p class=\"hint\">No run given: strength starts at 300 of 1000, grows with each prediction kept and fades each night.</p>"),
    }
    if let Some(l) = live { if !l.note.is_empty() { let _ = write!(o, "<p class=\"hint\">{}</p>", esc(&l.note)); } }
    o.push_str("</div>");
    // Cost.
    let reach = |x: i64| if x <= c.fast { "every brain, even the fast one" } else if x <= c.slow { "a think (the slow brain), unless stress cuts its ceiling below this" } else { "idle time and sleep only" };
    let _ = write!(o, "<div class=\"part\"><h3>Worst-case cost</h3><table class=\"nums\"><tr><td>asked</td><td>{} fuel</td></tr><tr><td>told a record</td><td>{} fuel</td></tr><tr><td>a night</td><td>{} fuel</td></tr></table><p class=\"hint\">Worked out from the description, sub-habits included; one fuel is about one link read. Reachable by {}.</p>", b.ask, b.observe, b.forget, reach(b.ask));
    if let Some(l) = live { if l.asks > 0 { let _ = write!(o, "<p class=\"hint\">Measured: {:.1} fuel a firing.</p>", l.fuel_per_fire); } }
    o.push_str("</div></div>");
    let _ = write!(o, "<details><summary>The description</summary><pre>{}</pre></details></section>", esc(&d.to_string()));
    o
}

/// A page of cards, with its stylesheet (light and dark, following the reader's setting).
pub fn page(title: &str, intro: &str, cards: &[String]) -> String {
    let mut o = String::new();
    let _ = write!(o, "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{}</title><style>{CSS}</style></head><body><main><h1>{}</h1><div class=\"intro\">{intro}</div><nav>", esc(title), esc(title));
    for c in cards { if let Some(i) = c.find("id=\"h-") { let rest = &c[i + 6..]; let id = &rest[..rest.find('"').unwrap_or(0)]; let _ = write!(o, "<a href=\"#h-{id}\">{id}</a>"); } }
    o.push_str("</nav>");
    for c in cards { o.push_str(c); }
    o.push_str("</main></body></html>\n");
    o
}

const CSS: &str = r#"
:root{--bg:#fbfaf7;--fg:#1f2328;--muted:#5d6670;--card:#ffffff;--line:#dcd8cf;--accent:#2f6f8f;--yes:#2e7d4f;--no:#a5492f;--chip:#eef3f6;--bar:#cfe0e8}
@media (prefers-color-scheme: dark){:root:not([data-theme="light"]){--bg:#15181b;--fg:#e6e3dc;--muted:#9aa3ab;--card:#1e2226;--line:#343a40;--accent:#7cb6d4;--yes:#6cc28f;--no:#e08c72;--chip:#26313a;--bar:#2f4a58}}
:root[data-theme="dark"]{--bg:#15181b;--fg:#e6e3dc;--muted:#9aa3ab;--card:#1e2226;--line:#343a40;--accent:#7cb6d4;--yes:#6cc28f;--no:#e08c72;--chip:#26313a;--bar:#2f4a58}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--fg);font:16px/1.5 system-ui,-apple-system,"Segoe UI",sans-serif}
main{max-width:1080px;margin:0 auto;padding:24px 16px 64px}h1{font-size:1.6rem;margin:0 0 8px}.intro{color:var(--muted);max-width:72ch}.intro p{margin:6px 0}
nav{display:flex;flex-wrap:wrap;gap:8px;margin:16px 0 24px}nav a{color:var(--accent);text-decoration:none;border:1px solid var(--line);border-radius:999px;padding:2px 10px;font-size:.9rem}
.hcard{background:var(--card);border:1px solid var(--line);border-radius:10px;padding:16px 18px;margin:0 0 28px}
.hcard header{display:flex;flex-wrap:wrap;align-items:baseline;gap:10px}.hcard h2{margin:0;font-size:1.3rem;font-family:ui-monospace,Menlo,monospace}
.kind,.size{font-size:.8rem;color:var(--muted);border:1px solid var(--line);border-radius:999px;padding:0 8px}
.english{margin:12px 0 4px;padding-left:22px}.english li{margin:2px 0}
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(300px,1fr));gap:14px;margin-top:12px}.part{border-top:2px solid var(--line);padding-top:6px;min-width:0}.part.wide{grid-column:1/-1}
h3{margin:0 0 6px;font-size:.85rem;letter-spacing:.06em;text-transform:uppercase;color:var(--muted)}
.hint{color:var(--muted);font-size:.88rem}.chips{display:flex;flex-wrap:wrap;gap:6px}.chip{background:var(--chip);border-radius:6px;padding:2px 8px;font-family:ui-monospace,Menlo,monospace;font-size:.9rem}
table{border-collapse:collapse;width:100%;font-size:.9rem}td,th{text-align:left;vertical-align:top;padding:4px 6px;border-bottom:1px solid var(--line)}th{color:var(--muted);font-weight:600}
table.nums td:last-child{text-align:right;font-variant-numeric:tabular-nums;white-space:nowrap}code,pre{font-family:ui-monospace,Menlo,monospace;font-size:.86rem}
pre{overflow-x:auto;background:var(--chip);padding:10px;border-radius:6px}
.branch{border-left:3px solid var(--accent);padding:4px 10px;margin:8px 0}.cond .where{font-size:.75rem;color:var(--muted);text-transform:uppercase;letter-spacing:.05em;margin-right:6px}
.ways{display:grid;grid-template-columns:1fr 1fr;gap:8px;margin-top:4px;font-size:.92rem}.yes{border-left:2px solid var(--yes);padding-left:8px}.no{border-left:2px solid var(--no);padding-left:8px}
@media (max-width:560px){.ways{grid-template-columns:1fr}}
.push{margin:6px 0}.bar,.meter{height:8px;background:var(--chip);border-radius:4px;overflow:hidden;margin:3px 0}.bar span,.meter span{display:block;height:100%;background:var(--accent)}
.hist{display:flex;align-items:flex-end;gap:2px;height:40px;margin:6px 0;border-bottom:1px solid var(--line)}.hist span{flex:1;background:var(--bar);min-height:1px}
.belief{margin:10px 0 0;font-size:1.05rem}details{margin-top:10px}summary{cursor:pointer;color:var(--accent)}
"#;
