//! A quick look at one stage-5 village: `cargo run --release --example stage5_smoke -- <seed> <people> <days> <mode>`.
use fv_mind_lab::village::runs::{run, Setup};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let seed: u64 = a.get(1).and_then(|x| x.parse().ok()).unwrap_or(1);
    let n: usize = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(20);
    let days: u32 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(3);
    let mode = a.get(4).cloned().unwrap_or("s5+habits".into());
    let mut s = Setup::new(seed, n, days); s.apply_mode(&mode);
    let t0 = std::time::Instant::now();
    let (rec, v) = run(&s, 1, None);
    println!("{mode}: {:.1} s, hash {:016x}, meals {} drinks {}", t0.elapsed().as_secs_f64(), rec.hash, rec.day.iter().map(|d| d.meals).sum::<u32>(), rec.day.iter().map(|d| d.drinks).sum::<u32>());
    for p in v.folk.iter().take(n) {
        let Some(s5) = p.s5() else { continue };
        let st = s5.stats;
        let (h, m): (u32, u32) = s5.models.iter().fold((0, 0), |a, x| (a.0 + x.hits.iter().sum::<u32>(), a.1 + x.misses.iter().sum::<u32>()));
        let made: Vec<String> = s5.belt.as_ref().map(|b| b.made.iter().map(|x| format!("n{} {}", x.0 / 301, x.4)).collect()).unwrap_or_default();
        if p.i == 1 { if let Some(b) = s5.belt.as_ref() { debug_belt(b); } }
        println!("{:2} q {} habit {} thought {} right t {}/{} h {}/{} came {} tom {h}/{m} made {:?}", p.i, st.questions, st.by_habit, st.thought, st.right_think, st.scored_think, st.right_habit, st.scored_habit, st.came, made);
    }
}
#[allow(dead_code)]
fn debug_belt(b: &fv_mind_lab::habits::belt::Belt) {
    use fv_mind_lab::habits::run::St;
    let m = b.maker.as_ref().unwrap();
    println!("  stats {:?}", b.stats);
    let mut mm = m.clone(); let (out, used) = mm.ask(&fv_mind_lab::habits::lang::rec(), 40_000_000); println!("  make now: {:?} used {used}", out.as_ref().map(|o| match o { fv_mind_lab::habits::run::Out::Made(_, made, _) => format!("{made:?}"), _ => "other".into() }));
    for s in &m.slots { match s { St::T(t) => { for (k, c) in t.keys.iter().zip(&t.cells) { println!("  q {:?} {:?}", &k[..4], &c[..2]); } } St::R(r) => { let v: Vec<_> = r.iter().collect(); let mut by = std::collections::BTreeMap::new(); for x in &v { *by.entry(x[fv_mind_lab::habits::lang::F::Who as usize]).or_insert(0) += 1; } println!("  log {} records {:?}", v.len(), by); } } }
}
